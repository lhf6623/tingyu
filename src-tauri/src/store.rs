use std::fs;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager};

use crate::auth::Session;

const SERVICE: &str = "com.hf.music.desktop";
const ACCOUNT: &str = "music-session";
const HINT_FILE: &str = "session-hint.json";

/// state.json 属于播放器，前端每次保存都会整份覆盖；会话提示单独放一个文件，
/// 由 Rust 独占读写，避免播放器状态把「有会话 / 待授权」冲掉。
#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct SessionHint {
    /// 上次确认过：钥匙串里有会话。false 表示用户已经退出 / 放弃，不必再探测。
    pub has_session: bool,
    /// 只用于授权页展示，不含 token。
    pub account_label: Option<String>,
    pub expire_time: Option<String>,
}

impl SessionHint {
    pub fn from_session(session: &Session) -> Self {
        Self {
            has_session: true,
            account_label: session.account_label(),
            expire_time: session.expire_time.clone(),
        }
    }
}

fn entry() -> Result<keyring::Entry, keyring::Error> {
    keyring::Entry::new(SERVICE, ACCOUNT)
}

/// 未映射错误的底层读取，供「静默探测」和「显式恢复」共用。
fn read_session() -> Result<Option<Session>, keyring::Error> {
    let entry = entry()?;
    match entry.get_password() {
        Ok(raw) => match serde_json::from_str::<Session>(&raw) {
            Ok(session) if !session.token.is_empty() => Ok(Some(session)),
            _ => Ok(None),
        },
        Err(keyring::Error::NoEntry) => Ok(None),
        Err(error) => Err(error),
    }
}

/// 只存最小音乐会话（token / snsUserID / 到期字段），账号 AT 不落地。
///
/// macOS 上不用 keyring 的 set_password：它为了判断条目是否存在，会先
/// find_generic_password（实际读取数据），旧构建留下的 ACL 会在这里弹系统授权框。
/// 这里直接 SecItemUpdate：扫码拿到的新会话只写入、不读取；条目不存在再新增。
#[cfg(target_os = "macos")]
pub fn save_session(session: &Session) -> Result<(), String> {
    use core_foundation::data::CFData;
    use security_framework::item::{
        update_item, ItemClass, ItemSearchOptions, ItemUpdateOptions, ItemUpdateValue,
    };

    let payload = serde_json::to_vec(session).map_err(|e| e.to_string())?;
    let mut search = ItemSearchOptions::new();
    search
        .class(ItemClass::generic_password())
        .service(SERVICE)
        .account(ACCOUNT);
    let mut update = ItemUpdateOptions::new();
    update.set_value(ItemUpdateValue::Data(CFData::from_buffer(&payload)));

    match update_item(&search, &update) {
        Ok(()) => Ok(()),
        // errSecItemNotFound：还没有条目，走 keyring 新增（新增不会读取旧数据）。
        Err(error) if error.code() == -25300 => entry()
            .and_then(|entry| entry.set_password(&String::from_utf8_lossy(&payload)))
            .map_err(|error| format!("写入系统凭据失败：{error}")),
        Err(error) => Err(format!("写入系统凭据失败：{error}")),
    }
}

#[cfg(not(target_os = "macos"))]
pub fn save_session(session: &Session) -> Result<(), String> {
    let payload = serde_json::to_string(session).map_err(|e| e.to_string())?;
    entry()
        .and_then(|e| e.set_password(&payload))
        .map_err(|e| format!("写入系统凭据失败：{e}"))
}

pub fn load_session() -> Result<Option<Session>, String> {
    read_session().map_err(|error| format!("读取系统凭据失败：{error}"))
}

pub fn clear_session() {
    if let Ok(entry) = entry() {
        let _ = entry.delete_credential();
    }
}

/// 启动探测的三态。
pub enum SessionProbe {
    /// 钥匙串可读，且拿到了有效会话：直接登录。
    Found(Session),
    /// 钥匙串里没有这个条目：没登录。
    Missing,
    /// 条目在，但不允许静默读取（需要用户点授权）：停在应用内授权页。
    Locked,
}

/// 启动时只做一次「不弹系统框」的探测。
///
/// macOS 的钥匙串授权框是 SecKeychain API 自动弹的；disable_user_interaction
/// 期间调用会直接返回错误，而不是弹框。这样启动时可以区分：
/// - 已被系统信任（选了「始终允许」）→ 直接拿到会话，直接登录；
/// - 只点过「允许」/换了构建 → 返回 Locked，前端停在授权页等用户点击；
/// - 没有条目 → 登录页。
///
/// 如果连「关闭用户交互」都失败，说明这个进程没法安全探测，直接按 Locked 处理，
/// 宁可不自动登录，也不在启动时弹框。
pub fn probe_session() -> SessionProbe {
    #[cfg(target_os = "macos")]
    {
        use security_framework::os::macos::keychain::SecKeychain;

        // 先只查条目属性。关闭用户交互时，如果 ACL 不信任当前进程，
        // SecKeychainFindGenericPassword 可能直接返回「找不到」而不是「需要授权」；
        // 先确认条目存在，才能把后者正确归到 Locked。
        if !keychain_item_exists() {
            return SessionProbe::Missing;
        }
        let Ok(_guard) = SecKeychain::disable_user_interaction() else {
            return SessionProbe::Locked;
        };
        match read_session() {
            Ok(Some(session)) => SessionProbe::Found(session),
            // 条目存在但数据读不出来：需要用户点授权，不能当成未登录。
            Ok(None) | Err(_) => SessionProbe::Locked,
        }
    }

    #[cfg(not(target_os = "macos"))]
    {
        // Windows 凭据管理器没有系统授权框，读取失败按「需要用户重试」处理。
        match read_session() {
            Ok(Some(session)) => SessionProbe::Found(session),
            Ok(None) => SessionProbe::Missing,
            Err(_) => SessionProbe::Locked,
        }
    }
}

/// 只读钥匙串条目属性，不读密码数据，因此不会弹系统授权框。
#[cfg(target_os = "macos")]
fn keychain_item_exists() -> bool {
    use security_framework::item::{ItemClass, ItemSearchOptions};

    let mut options = ItemSearchOptions::new();
    options
        .class(ItemClass::generic_password())
        .service(SERVICE)
        .account(ACCOUNT)
        .load_attributes(true)
        .limit(1);
    matches!(options.search(), Ok(items) if !items.is_empty())
}

fn hint_path(app: &AppHandle) -> Result<PathBuf, String> {
    let dir = app.path().app_config_dir().map_err(|e| e.to_string())?;
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    Ok(dir.join(HINT_FILE))
}

/// None 表示提示文件不存在或损坏：启动时需要探测一次钥匙串。
/// Some(false) 表示用户明确退出 / 放弃过：不必再探测。
pub fn load_hint(app: &AppHandle) -> Option<SessionHint> {
    let path = hint_path(app).ok()?;
    let raw = fs::read_to_string(path).ok()?;
    serde_json::from_str(&raw).ok()
}

pub fn save_hint(app: &AppHandle, hint: &SessionHint) -> Result<(), String> {
    let path = hint_path(app)?;
    let payload = serde_json::to_vec(hint).map_err(|e| e.to_string())?;
    let temp = path.with_extension("json.tmp");
    fs::write(&temp, payload).map_err(|e| e.to_string())?;
    fs::rename(&temp, &path).map_err(|e| e.to_string())
}

pub fn clear_hint(app: &AppHandle) {
    let _ = save_hint(app, &SessionHint::default());
}

/// 登录 / 授权读取成功后记录：钥匙串里有会话，并带上账号尾号与到期日。
pub fn remember_session(app: &AppHandle, session: &Session) -> SessionHint {
    let hint = SessionHint::from_session(session);
    if let Err(error) = save_hint(app, &hint) {
        eprintln!("[session] 写入会话提示失败：{error}");
    }
    hint
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hint_round_trips_without_secret() {
        let hint = SessionHint {
            has_session: true,
            account_label: Some("尾号 1234".into()),
            expire_time: Some("20261212120000".into()),
        };
        let raw = serde_json::to_string(&hint).unwrap();
        let loaded: SessionHint = serde_json::from_str(&raw).unwrap();

        assert!(loaded.has_session);
        assert_eq!(loaded.account_label.as_deref(), Some("尾号 1234"));
        assert_eq!(loaded.expire_time.as_deref(), Some("20261212120000"));
        assert!(!raw.contains("token"));
    }

    #[test]
    fn old_hint_with_scope_still_loads() {
        // 旧版本提示文件里有 scope 字段；serde 默认忽略未知字段，升级后不会卡住。
        let loaded: SessionHint =
            serde_json::from_str(r#"{"hasSession":true,"scope":"mac:old","accountLabel":"尾号 9"}"#)
                .unwrap();
        assert!(loaded.has_session);
        assert_eq!(loaded.account_label.as_deref(), Some("尾号 9"));
    }

    #[test]
    fn default_hint_is_logged_out() {
        assert!(!SessionHint::default().has_session);
    }
}
