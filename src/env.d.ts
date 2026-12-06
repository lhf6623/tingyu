/// <reference types="vite/client" />

/**
 * 显式补一份 ImportMeta.env 声明。
 *
 * vite/client 本身已经声明过；这里再写一次是为了照顾没加载 reference 的
 * IDE / Vue 语言服务：否则 import.meta.env 会报「ImportMeta 上不存在 env」。
 * 接口声明会与 vite/client 合并，不会重复定义。
 */
interface ImportMetaEnv {
  readonly DEV: boolean;
  readonly PROD: boolean;
  readonly MODE: string;
  readonly BASE_URL: string;
}

interface ImportMeta {
  readonly env: ImportMetaEnv;
}

/** 构建时由 vite.config.ts 从 package.json 注入的版本号。 */
declare const __APP_VERSION__: string;
