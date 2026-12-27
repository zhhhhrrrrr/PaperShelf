# PaperShelf

面向科研阅读与文献整理的 Windows 原生论文书架与 PDF 阅读器，基于 **Rust 2024 + GPUI + PDFium + SQLite** 构建。

以「温润学术纸感」为视觉基调，兼顾本地秒开、无 Electron 内存开销、Markdown 双向知识管理与离线/在线学术辅助能力。

## 核心特性

- **原生轻量体验**：单可执行文件 + `pdfium.dll` 即可独立运行，无需安装 Python、Node.js 或浏览器内核。
- **高效 PDF 阅读与标注**：内置 PDFium 渲染、目录大纲、全文检索、划词高亮、笔记摘录与批注跳转。
- **双链 Markdown 知识库**：
  - 支持 `[[wikilink]]` 论文/专题/知识树双向跳转与 `[[` 实时补全；
  - 内置专题综述编辑器，支持 Markdown 实时渲染（表格、代码块、可点击复选框、外链与 `papershelf://jump/` 跨论文锚点）、`Ctrl+Z/Y` 撤销重做、自动防抖保存与 YAML Frontmatter 保护；
  - 支持阅读划词一键「摘录到专题综述」及同专题论文清单实时筛选与同步。
- **学术翻译与 AI 辅助**：
  - 划词/段落翻译支持本地离线词典（ECDICT）、离线翻译模型及自定义 OpenAI 兼容 API；
  - 支持接入 BabelDOC 进行保留双栏与公式排版的整篇 PDF 双语翻译。
- **本地优先与隐私边界**：文献库以标准文件夹 + Markdown + SQLite 存储在本地，不锁定格式（兼容 Obsidian）；API 密钥仅存本机，阅读与检索零后台联网。

## 快速使用（绿色发行版）

从 [Releases](../../releases) 下载 `PaperShelf-v1.0.0-windows-x64.zip` 并解压，目录内仅包含：

```text
PaperShelf/
├── PaperShelf.exe
├── pdfium.dll
├── LICENSE
└── README.md
```

双击 `PaperShelf.exe` 即可启动，首次打开可在软件内选择或新建本地论文库目录。

> 提示：程序默认自动定位同级或上级目录中的论文库，也可通过环境变量 `PAPERSHELF_HOME` 指定数据根目录，通过 `PAPERSHELF_PDFIUM` 指定自定义 `pdfium.dll` 路径。

## 从源码构建

### 环境要求

- Windows 10 / 11 (x64)
- Rust 2024 工具链（`rustc` / `cargo`）
- Visual Studio MSVC C++ 构建工具与 Windows 10/11 SDK（含 `rc.exe` 用于嵌入应用图标）

### 构建与测试

```powershell
# 运行全部单元测试
cargo test --locked

# 编译发布版
cargo build --release --locked

# 或使用一键构建脚本（自动输出 PaperShelf-Native.exe）
.\build.ps1

# 打包正式绿色发行版与干净源码包（输出至 dist/）
.\package-release.ps1
```

## 项目结构

```text
.
├── assets/                 # 应用图标 (app.ico) 与 Windows 资源脚本 (app.rc)
├── docs/                   # 架构、设计与验证记录
├── src/                    # Rust / GPUI 核心源码
├── build.rs                # 编译期自动调用 rc.exe 嵌入应用图标
├── build.ps1               # 一键发布构建脚本
├── package-release.ps1     # GitHub Release 绿色发行版打包脚本
├── Cargo.toml / Cargo.lock
└── LICENSE
```

## 开源协议

本项目基于 [MIT License](LICENSE) 开源。第三方依赖与组件许可说明见 [THIRD_PARTY_LICENSES.md](THIRD_PARTY_LICENSES.md) 与 [LICENSE-GPUI-INPUT](LICENSE-GPUI-INPUT)。
