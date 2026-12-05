//! 当前歌曲封面的主色调。
//!
//! 封面来自两个 CDN：`dbankcdn.cn` 带 `Access-Control-Allow-Origin: *`，
//! `image.tingmall.com` 不带。后者在前端 `<img>` 能正常显示，但画进 canvas 会 taint，
//! `getImageData` 拿不到像素。所以取色放在 Rust：下载原图 → 解码 → 缩到 64×64 →
//! 按色相分桶、用饱和度加权选出主色。结果按 URL 缓存，来回切歌不会重复下载。
//!
//! 纯装饰用途：任何一步失败都返回 `None`，不弹错、不重试、不影响播放。

use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};

use serde::Serialize;

use crate::api::Client;
use crate::parse::is_safe_resource_url;

/// 前端拿到的封面主色调。`hex` 可直接写进 CSS；`rgb` 方便再算透明度。
#[derive(Serialize, Clone, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct CoverColor {
    pub hex: String,
    pub rgb: [u8; 3],
}

/// 单张封面允许下载的上限。1000×1000 的真实封面约 40–160 KB，12 MB 只为防异常响应。
const MAX_IMAGE_BYTES: usize = 12 * 1024 * 1024;
/// 缓存多少张封面就整体清空，避免长时间播放把内存越攒越大。
const CACHE_LIMIT: usize = 128;

static CACHE: OnceLock<Mutex<HashMap<String, Option<CoverColor>>>> = OnceLock::new();

fn cache() -> &'static Mutex<HashMap<String, Option<CoverColor>>> {
    CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

/// 取一张封面的主色调；失败（白名单外 / 网络 / 解码）一律返回 `None`。
pub async fn dominant_color(client: &Client, url: &str) -> Option<CoverColor> {
    if !is_safe_resource_url(url) {
        return None;
    }
    if let Some(cached) = cache().lock().ok().and_then(|guard| guard.get(url).cloned()) {
        return cached;
    }
    let color = match client.fetch_image(url, MAX_IMAGE_BYTES).await {
        // 解码是同步且吃 CPU 的，放到阻塞线程池，别占住异步运行时。
        Ok(bytes) => tokio::task::spawn_blocking(move || pick_from_bytes(&bytes))
            .await
            .ok()
            .flatten(),
        Err(_) => None,
    };
    // 失败也缓存：同一张坏图不必每次切歌都重新下载一遍。
    if let Ok(mut guard) = cache().lock() {
        if guard.len() >= CACHE_LIMIT {
            guard.clear();
        }
        guard.insert(url.to_string(), color.clone());
    }
    color
}

fn pick_from_bytes(bytes: &[u8]) -> Option<CoverColor> {
    let decoded = image::load_from_memory(bytes).ok()?;
    // 缩到 64×64 再统计：原图逐像素扫一遍没必要，缩样也顺带做了轻微混色。
    let thumb = decoded.thumbnail(64, 64).to_rgba8();
    pick_dominant(&thumb)
}

/// 按 24 个色相桶加权统计，返回权重最大的桶的平均色。
///
/// 权重用 `饱和度^1.6 × 中等亮度偏好`：大面积白底 / 黑边不会压过真正有颜色的部分，
/// 但灰阶像素仍保留 0.02 的底权重，纯黑白封面最后能拿到灰而不是空结果。
fn pick_dominant(image: &image::RgbaImage) -> Option<CoverColor> {
    let mut buckets = [[0.0f64; 4]; 24];
    for pixel in image.pixels() {
        let [r, g, b, a] = pixel.0;
        if a < 8 {
            continue;
        }
        let (hue, saturation, lightness) = rgb_to_hsl(r, g, b);
        // 纯白 / 纯黑通常是底或描边，不是「主色调」。
        if lightness <= 0.05 || lightness >= 0.94 {
            continue;
        }
        let weight = saturation.powf(1.6).max(0.02) * (1.0 - (lightness - 0.5).abs() * 0.8);
        let bucket = &mut buckets[((hue * 24.0) as usize).min(23)];
        bucket[0] += r as f64 * weight;
        bucket[1] += g as f64 * weight;
        bucket[2] += b as f64 * weight;
        bucket[3] += weight;
    }
    let best = buckets.iter().max_by(|a, b| a[3].total_cmp(&b[3]))?;
    if best[3] <= 0.0 {
        return None;
    }
    let rgb = [
        (best[0] / best[3]).round().clamp(0.0, 255.0) as u8,
        (best[1] / best[3]).round().clamp(0.0, 255.0) as u8,
        (best[2] / best[3]).round().clamp(0.0, 255.0) as u8,
    ];
    Some(CoverColor { hex: format!("#{:02x}{:02x}{:02x}", rgb[0], rgb[1], rgb[2]), rgb })
}

/// HSL，色相归一化到 [0,1)。用于按色相分桶并计算饱和度权重。
fn rgb_to_hsl(r: u8, g: u8, b: u8) -> (f64, f64, f64) {
    let r = r as f64 / 255.0;
    let g = g as f64 / 255.0;
    let b = b as f64 / 255.0;
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let lightness = (max + min) / 2.0;
    let delta = max - min;
    if delta == 0.0 {
        return (0.0, 0.0, lightness);
    }
    let denominator = 1.0 - (2.0 * lightness - 1.0).abs();
    let saturation = if denominator == 0.0 { 0.0 } else { delta / denominator };
    let sector = if max == r {
        ((g - b) / delta).rem_euclid(6.0)
    } else if max == g {
        (b - r) / delta + 2.0
    } else {
        (r - g) / delta + 4.0
    };
    (sector / 6.0, saturation, lightness)
}

#[cfg(test)]
mod tests {
    use image::{Rgba, RgbaImage};

    use super::*;

    fn solid(color: [u8; 3], size: u32) -> RgbaImage {
        RgbaImage::from_pixel(size, size, Rgba([color[0], color[1], color[2], 255]))
    }

    #[test]
    fn solid_color_returns_itself() {
        let color = pick_dominant(&solid([200, 20, 30], 8)).expect("color");
        assert_eq!(color.rgb, [200, 20, 30]);
        assert_eq!(color.hex, "#c8141e");
    }

    #[test]
    fn light_background_does_not_beat_saturated_subject() {
        let mut image = solid([250, 250, 250], 32);
        for y in 8..24 {
            for x in 8..24 {
                image.put_pixel(x, y, Rgba([20, 80, 200, 255]));
            }
        }
        let color = pick_dominant(&image).expect("color");
        assert_eq!(color.rgb, [20, 80, 200]);
    }

    #[test]
    fn grayscale_still_yields_gray() {
        let color = pick_dominant(&solid([90, 90, 90], 8)).expect("color");
        assert!(color.rgb.iter().all(|channel| channel.abs_diff(90) <= 1));
    }

    #[test]
    fn decodes_png_bytes() {
        let image = solid([10, 120, 220], 16);
        let mut encoded = std::io::Cursor::new(Vec::new());
        image::DynamicImage::ImageRgba8(image)
            .write_to(&mut encoded, image::ImageFormat::Png)
            .expect("encode");
        let color = pick_from_bytes(encoded.get_ref()).expect("color");
        assert_eq!(color.rgb, [10, 120, 220]);
    }
}
