# 第三方依赖与资产许可清单

本文档记录 `PaperShelf-Native` 直接依赖的开源组件、运行时动态库及可选用户数据资产的许可边界。

## 1. 直接 Rust 依赖（见 `Cargo.toml` 与 `Cargo.lock`）

| 组件 | 版本 | 许可 | 用途 |
|---|---|---|---|
| `gpui` | `0.2.2` | Apache-2.0 | 原生桌面 UI 与 GPU 渲染框架 |
| `rusqlite`（`bundled`, `serialize`） | `0.37` | MIT（内置 SQLite 为 Public Domain） | 本地文献库与只读 ECDICT 词典访问 |
| `serde` / `serde_json` | `1` | MIT OR Apache-2.0 | 会话、元数据、模型配置与备份清单序列化 |
| `libloading` | `0.8` | ISC | 运行时动态加载 `pdfium.dll` |
| `image` | `0.25` | MIT OR Apache-2.0 | PDF 渲染像素与剪贴板贴图编解码 |
| `smallvec` | `1` | MIT OR Apache-2.0 | 小数组栈上优化 |
| `unicode-segmentation` | `1` | MIT OR Apache-2.0 | 文本选区与中文/英文分词边界 |
| `async-channel` | `2` | Apache-2.0 OR MIT | UI 与后台工作线程无阻塞通信 |
| `raw-window-handle` | `0.6` | MIT OR Apache-2.0 OR Zlib | Windows 原生窗口句柄集成 |

> 注：`Cargo.lock` 固定全部传递依赖；`proc-macro-error2 v2.0.1` 当前由 Cargo 提示未来 Rust 版本兼容性告警（不影响当前 Rust 2024 编译）。

## 2. 改编代码归属

- `src/input.rs` 改编自 Zed Industries 的 `gpui 0.2.2` `examples/input.rs`，完整保留原始许可文件 `LICENSE-GPUI-INPUT`。

## 3. 运行时动态库（独立打包）

- **PDFium (`pdfium.dll`)**：Apache-2.0 / BSD-3-Clause（Google / Chromium PDFium 项目）。
  - 运行时优先加载与 `PaperShelf-Native.exe` 同目录的 `pdfium.dll`（亦可通过环境变量 `PAPERSHELF_PDFIUM` 指定）。
  - 源码仓库不提交二进制 DLL；分发压缩包时将 `PaperShelf-Native.exe` 与 `pdfium.dll` 一并放入同一目录即可在干净 Windows x64 环境独立运行。

## 4. 可选本地用户资产（不随仓库或安装包分发）

- **ECDICT 词典库（`ecdict.db`）**：MIT 许可，由用户自行置于本地资源目录供离线划词只读查询。
- **期刊/会议分级目录（CCF / 中科院等）**：受原发布机构版权或使用条款约束，软件仅提供本地导入与匹配引擎，不随代码或发行包分发任何受限分级数据。
- **外部 CLI 工具**：`Codex CLI`（OpenAI）与 `BabelDOC` 均为用户本机按需调用的外部工具，不打包进可执行文件；API 凭据仅存于用户本地 `auth.json`，严格排除出仓库、日志、导出与备份。
