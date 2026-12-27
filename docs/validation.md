# 原生预览验证记录

## 样本与范围

以同机 24 页论文及其双语版首页为样本，依次请求宽度 1050、1400、1700、1950 像素，上限 420 万像素。原文最后一档实际为 1774 × 2365，双语最后一档为 1950 × 1300。每组只做一次连续测量。后台单线程 PDFium 只保留每份可见文档最近一页的解析句柄和文字几何数据，离开阅读界面后释放。

| 样本 | 引擎 | 首次 | 第二次 | 第三次 | 第四次 |
|---|---|---:|---:|---:|---:|
| 原文 | PDFium | 25 ms | 13 ms | 16 ms | 14 ms |
| 原文 | PDF.js | 96 ms | 40 ms | 34 ms | 32 ms |
| 双语 | PDFium | 496 ms | 28 ms | 29 ms | 33 ms |
| 双语 | PDF.js | 1307 ms | 81 ms | 86 ms | 78 ms |

两边都已打开文档，计时包括取页、光栅化、文字和批注读取。两套引擎对文字定位、注释绘制和缓存的处理不同。未测整窗呈现、GPU 上传、手指停止滚动到屏幕清晰的完整延迟，不能用这些数值推算帧率。

## 资源

最终 Windows 隐藏窗口验证，138 篇本地论文全部定位。进程私有内存抽样为书架 50 MiB、原文显示 69 MiB、双语 296 MiB、放大 302 MiB、分屏 303 MiB、关闭回库 70 MiB。数据不含独立显存。启动至首次测试日志约 1.30 秒，含测试计时器等待，不能视为冷启动基准。

## 迁移判断

继续并行验证，保留稳定版。还需要对比新旧版真实窗口启动、空闲、连续滚动、长时间切换和关闭延迟。性能门槛尚未全部通过。纯译文缺少真实样本。中文组合输入测试调用输入处理器，尚未覆盖系统输入法候选框、可见窗口的拖放和剪贴板端到端操作。

目前采用 GPUI 原生控件与改编的单行输入示例。下一步独立评估 GPUI Component 的 Editor、InputState、中文组合输入和长文本虚拟化，另测 Markdown 图片和公式布局。暂不承诺替换 CodeMirror。参考 https://docs.rs/gpui-component/latest/gpui_component/input/index.html

## 高倍率修复

以上计时仅代表整页预览，不含新增高清区域。旧版隐藏窗口返回了负宽度，旧的窗口测试和内存抽样不能代表真实桌面上的高倍率表现。修复后在 1250 × 800 逻辑窗口、125% 缩放、400% 适宽倍率下，双语首页以 6090 像素宽绘制 6 块可见区域，整页预览宽 2509。设置 PAPERSHELF_ZOOM_FIXTURE 为本机测试论文目录后运行 cargo test check_zoom 可验证裁切位置与文字像素。

## 2026-12-15 · A 版布局首批原生改动
7 项单元测试通过。隐藏窗口冒烟测试只读加载 138 篇，验证最近阅读顺序、折叠前后专题筛选一致、详情宽度与折叠状态恢复及双窗阅读回归。未人工验收桌面视觉、鼠标双击和左右分隔条。

## 2026-12-15 · 四向分屏
7 项测试和隐藏窗口实库冒烟通过。直接调用拖放处理函数验证四边与中心，检查焦点、合并、上下布局和比例恢复。真实鼠标拖标签、下窗选词与快捷键尚未桌面验收。

## 四向拖放预览
9 项单测通过。在隐藏窗口发送标签鼠标按下、移动至上左右中、移出、移至下方再松开，验证预览状态、43% 分隔比例及下方放置。未作可见窗口视觉验收。

## 标签栏与快捷打开
9 项单测通过。隐藏窗口模拟点击加号，注入标题并调用 Enter 处理函数，确认新标签打开且文献库查询不变。外点关闭与 Esc 处理、四向拖动通过。标签溢出列表与实际视觉效果尚未人工验收。

## 原生标签菜单
9 项单元测试和隐藏窗口冒烟通过。实库只读，模拟右键和点击置顶，验证会话恢复置顶与锁定、关闭保护、批量关闭、分屏和恢复标签页码与版本。当前会话内保留 50 个关闭记录。未实际启动资源管理器或覆盖剪贴板。

## 原生命令与工作区设置首版
10 项单元测试和隐藏窗口冒烟通过。实库只读。模拟 Ctrl+P、输入 sxfp、Enter 触发上下分屏。验证设置键冲突、改绑、旧绑定失效、命名布局和临时会话恢复。尚未人工验收设置页视觉，也未实现主题、独立设置标签和配置文件导入导出。

## 原生设置标签与配色
11 项单测通过。隐藏窗口验证设置切换、Ctrl+W、深色背景、偏好恢复、37% 分屏、批注面板拖动 345 至 405 像素、设置搜索框 Ctrl+F 聚焦。未更改 Windows 系统主题或在可见窗口人工验收。

## 阅读区留白优先
13 项单元测试通过。隐藏窗口中批注栏从 345 拉至 405，78% 页面宽度保持 681.252 逻辑像素。单测覆盖放大时左侧锚点、留白耗尽后缩小、重新加载位置。

## 标题栏整合与设置迁移
13 项单元测试通过，隐藏窗口使用 138 篇只读快照。临时文件验证导出、导入、撤销、异常比例及快捷键冲突拒绝。Windows 125% 缩放下，WM_NCHITTEST 在应用名和空白位置返回 HTCAPTION，标签返回 HTCLIENT，三个系统按钮分别返回 8、9、20。未人工测试系统贴靠浮层与文件选择对话框。

## 2026-12-16 原生窗口回归修复
撤回自绘标题栏，保留配置导入导出。13 项单测及隐藏窗口回归通过。隔离资料库实例通过 MSAA 触发系统标题栏第 3 个按钮，UI Automation 分别验证 Maximized 与 Normal，再触发第 5 个按钮并等待进程退出。仅验证命中区域不足以证明操作成功。

## 2026-12-16 合并标题栏修复版
旧版实际点击最大化和关闭后状态不变。修复后在 125% 缩放隔离实例上鼠标点击最大化通过。test-window.ps1 通过目标窗口消息验证最大化和还原、双击标题栏、最小化、关闭、退出码及非空库会话 JSON。13 项单元测试和实库只读冒烟通过。尚未实际验证贴靠浮层和跨显示器拖动。

## 字号与布局
13 项单测、隐藏窗口回归和窗口状态测试通过。125% 缩放下独立实例点击字号 13，保存并重新启动，核对外观页截图与选择状态。旧版无字号 JSON 可导入。

## v0.9.1 文献列表第一批
14 项单测通过。实库只读冒烟验证全选、切换筛选清空选择、标题正反排序、反向连续选择、页数排序、复制文本顺序和双篇分屏状态。没有覆盖系统剪贴板。隔离库窗口最大化、还原、最小化和关闭测试通过。

## 列表收藏
Native 允许用户点击星标写入数据库与已有的资料信息、笔记元数据。隔离实例验证点星收藏、重启后从我的星标取消、保留译文路径与笔记正文，以及编号冲突拒绝写入。真实库测试仅做读取。

## 阅读状态
15 项单测与实库只读冒烟通过。隔离库窗口测试先收藏再从已读改为阅读中，重启并从阅读中筛选改为待读，确认筛选移除、数据库、资料信息、笔记同步，保留星标、正文和译文路径。

## 阅读状态撤销
状态变更后保留原筛选位置，主动切换筛选、搜索词或排序后刷新。隔离窗口在列表与 PDF 工具栏分别改为阅读中，通过 GPUI 派发 Ctrl+Z，确认数据库、笔记和 JSON 都恢复为已读。15 项单测和只读冒烟通过。

## 分支库
17 项单测和实库只读冒烟通过。隔离实例验证分支嵌套、会话文件、父级去重、拖入追加；测试构建派发 Ctrl+A 和 Ctrl+Z，四篇重复拖入同一分支，撤销后数据库专题与初始值一致。层级仅保存在 Native 会话内。

## PDF 查找
18 项单测与实库冒烟通过。隔离两页 PDF 测试同页多处、点击下一个后按 Enter、跨页、末项循环和零结果。

## 2026-12-17 · v0.9.1-A 专题只读核查、长标题悬浮与行右键菜单
实库 `E:\论文书架\PaperShelf` 只读核查（无活动 WAL）：共 138 篇，三源完全一致 127 篇，存在差异 11 篇，其中 0 篇真实冲突、0 篇空非空冲突、0 篇顺序差异。差异项为：`json=missing_field | md=match` 2 篇（`Fastball 视觉识别记忆测量`、`视觉事件相关电位综述`，DB 与 MD 专题一致、JSON 缺 `topics` 字段）；`json=missing_field | md=missing_field` 9 篇（DB 为空数组 `[]`，JSON 与 MD 均缺字段，语义等价为空专题）。代码审查确认 `favorite.rs` 的 `Edit::Topics` 容忍 JSON/MD 缺字段，但多文件写入仍非跨文件原子，且 `branch.rs::assign` 逐篇同步 `sync_all()` 在大批量时有阻塞 UI 风险（留待 v0.9.1-C 处理）。

21 项单元测试全部通过（新增标题截断阈值、菜单边界防出屏与 `file:///` URI 编码 3 项单测）。已部署入口 `PaperShelf-Native.exe`（SHA-256 `6D13C7296C9D0F99D851701C5569209036AB4F5E7C6416D404D0C0CBB9FD6A2A`）实库只读 `--smoke` 通过，覆盖行右键菜单定位、多选不清空、Esc 恢复焦点及全部既有回归。根据桌面截图反馈，列表标题已从两行折行改为全密度单行省略并调大字号（`theme::font(2.)`，默认 16px，悬浮提示同步调至默认正文字号 `theme::font(0.)`）。125% 缩放隔离窗口（4 篇合成论文：长标题+双语、短标题、缺 PDF、含 `#`/`%`/空格路径）验证默认与 1020×600 窄窗列对齐、长标题悬浮、右键菜单、外点关闭、缺文件错误提示，以及合并标题栏最大化/还原/双击/最小化/关闭、退出码 0 与会话落盘。未验证：在真实桌面实际拉起系统资源管理器或外部默认 PDF 阅读器、以及调大单行标题后的桌面最终视觉复核。

## 2026-12-17 · v0.9.1-B 后台打开、空格预览、清除最近阅读与详情增强
23 项单元测试全部通过（新增 `obsidian://open?path=` 中文/空格/`#`/`%` 编码单测，以及笔记正文预览提取与含空格/中文双链解析单测）。已部署入口 `PaperShelf-Native.exe`（SHA-256 `8A82041F30260130C9DE30282A4943D294D62239A875E9A1104F9733A0662136`）实库只读 `--smoke` 通过：验证中键后台打开新增标签但不抢占焦点（`active == None`）、空格预览实际完成 PDF 首页面出图（已修复 `receive` 丢弃预览渲染瓦片的缺陷）、不改写 `recent`/`tabs`/`active` 且关闭后立即释放未开标签文档的 `sizes`/`tiles` 与 PDFium 句柄、清除最近阅读清空历史且不删除论文、详情笔记缓存读取正常。未验证：在真实桌面实际点击 `Obsidian` 按钮拉起 `obsidian://` 协议客户端、空格预览浮层在真实窗口下的渲染观感与翻页流畅度、以及含真实双链的桌面点击跳转体验。

## 2026-12-18 · v0.9.1-C 分支完整管理、平铺关键词、组合筛选、智能集合与非阻塞批处理
27 项单元测试全部通过（0 编译告警），新增 5 项单测覆盖：无环层级守护（`descendants_and_cycle_guard`）、分支改名联动更新父级/自定义空分支/折叠状态（`rename_branch_updates_parents_and_custom_list_without_cycles`）、批处理计划去重跳过无变更论文（`batch_plan_deduplicates_noops`）、组合筛选与智能集合叠加（`combo_and_smart_filters_combine_cleanly`）、以及隔离临时库 SQLite + `资料信息.json` + Markdown 笔记三处同步写入、冲突拒绝与移除回退（`save_topics_writes_db_json_and_markdown_atomically`）。已部署入口 `PaperShelf-Native.exe`（SHA-256 `40CBF64D87DE92A3AD124446640C215C8E6545252AC8186CC8315C8476AD37F0`，已修复分支列表折叠时 `flex_1` 撑开大块空白的布局问题）实库只读 `--smoke` 通过，验证 138 篇关键词索引生成、内置智能集合与组合筛选生效、空分支新建/删除清理且零写入实库。回退备份位于 `E:\论文书架\PaperShelf-Resources\rust\pre-v091c-20261218011214`。未验证：在真实桌面可见窗口中交互测试分支新建/改名弹窗、长列表大批量后台写入时的进度条与失败清单重试卡片视觉布局、以及自定义智能集合和空分支跨重启后的端到端人工复核。

## 2026-12-18 · v0.9.1-D 全局检索、文件与目录导入、失联重连与回收站恢复
31 项单元测试全部通过（0 编译告警），新增 4 项单测覆盖：全局检索按元数据/笔记/批注/原文全文/译文全文/对话记录分组命中与可重建索引 `search-index-v1.json` 持久化（`global_search_groups_and_persists_index`）、纯 Rust SHA-256 向量校验（`sha256_known_vector`）、无数字前缀英文短目录名清洗与重名消歧（`folder_name_sanitizes_and_disambiguates`），以及隔离临时库完整导入与恢复演练（`import_duplicate_reconnect_and_trash_recovery_drill`：目录递归扫描+子目录专题映射、复制保留源文件、移动校验 SHA-256 后删源文件、同哈希与相似标题重复默认跳过且绝不自动合并、缺文件重连、移入 `.trash\<uid>\` 与完整恢复、仅删记录移至 `已保留文件\`、彻底删除）。已部署入口 `PaperShelf-Native.exe`（SHA-256 `CA8D919ECDA29CFA353FBBD1C880AA9D257F56583AFF5F1186B2B4BE1476AD5A`，含顶栏拆行与防越界裁剪修复）实库只读 `--smoke` 通过，验证 `Ctrl+F` 保持当前范围、`Ctrl+K` 全局检索弹窗打开/元数据命中/关闭、且零写入实库。回退备份位于 `E:\论文书架\PaperShelf-Resources\rust\pre-v091d-20261218114743`。未验证：在真实桌面弹出系统原生文件/目录选择框交互、大库首次后台“重建索引”扫描全量 PDF 的实际耗时、以及真实桌面下回收站卡片与导入弹窗的视觉复核。

## 2026-12-18 · v0.9.2 阅读器增强（缩放/适页、目录书签历史、查找升级、同篇对照、专注模式）
33 项单元测试全部通过（0 编译告警），新增/更新 3 项单测覆盖：25%–800% 缩放限幅与锚点保持（`anchor_and_zoom_limits`）、适页/实际大小、独立阅读历史后退前进及同篇对照同步（`fit_page_actual_size_history_and_pair_sync`）、以及整词/大小写敏感/跨行与连字符断行查找匹配（`find_whole_word_case_and_cross_line`）。已部署入口 `PaperShelf-Native.exe`（SHA-256 `7A1BF0C63D13B73150770DF134F599BC39CB6969146AD4F6BA7CAC6080C4CE29`，含适宽/适页/实际大小收纳至缩放百分比下拉菜单）实库只读 `--smoke` 42 步全部通过，新增覆盖 25%–800% 限幅、适页/实际大小、当前页书签增删、专注模式开关、查找选项切换、同篇原译对照同步/解绑/退出及独立阅读历史后退前进，且零写入实库。回退备份位于 `E:\论文书架\PaperShelf-Resources\rust\pre-v092-20261218131212`。未验证：在真实桌面可见窗口中双击选词/三击选段与空白双击适宽的手感、PDFium 真实书签提取与无书签文档本地标题推断的视觉排版、专注模式鼠标贴顶呼出浮动条的动画/位置表现，以及双窗同篇对照高速滚动时的桌面流畅度。

## 2026-12-18 · v0.9.3 批注与摘录（标准 PDF 批注写回、写前保护与摘录回链）
35 项单元测试全部通过（0 编译告警），新增 2 项隔离单测覆盖：PDFium 标准批注写入/修改/删除、内存保存后重新加载页数校验与写前备份恢复（`pdfium_write_edit_delete_annotation_and_recovery`，覆盖 Highlight/Underline/Strikeout/Square/Text 五类标准 PDF 批注及 `<paper_dir>\.papershelf-annot-bak\<filename>.bak` 写前保护），以及摘录原子持久化 `.papershelf-excerpts.json` 与追加写入论文 Markdown `## 阅读摘录` 时完整保留 YAML frontmatter 与原有正文（`excerpt_save_load_and_markdown_append_preserves_frontmatter`）。已部署入口 `PaperShelf-Native.exe`（SHA-256 `5C2EAA7C7E1DD7B7CCB506BDB8770273B14F9CA502DD9C967EBA0FAADC52D51B`，含专注模式真全屏、阅读工具栏收拢下拉与可展开二级标注工具栏）实库只读 `--smoke` 42 步全部通过，新增验证 5 种语义色表、`框选` 模式切换、右栏“批注/摘录”切换及双语/译文模式下禁止写批注的“仅原文”守护，且零写入实库。回退备份位于 `E:\论文书架\PaperShelf-Resources\rust\pre-v093-20261218142226`。未验证：在真实桌面可见窗口中专注模式真全屏进出、二级标注栏展开与拖选批注手感、以及用 Adobe Acrobat / Edge / Chrome 等外部阅读器打开实写后的 PDF 复核标准批注兼容性。

## 2026-12-19 · v0.9.4 Markdown（行内实时编辑、源码切换、相对 assets 贴图、冲突对比与可配版本历史）
39 项单元测试全部通过（0 编译告警），新增 4 项隔离单测覆盖：Markdown 块解析与显示时隐藏 YAML frontmatter 及首行重复 H1 标题并完整保留磁盘原文（`parse_markdown_blocks_and_hide_duplicate_title_and_yaml`）、HTML 注释（含旧版 `<!--ps8:...-->` 摘录元数据）仅显示隐藏与行内富文本/双链 `#page=N` 别名解析（`strip_html_comments_and_inline_spans_parse_ps8_and_wikilinks`）、原子保存/崩溃草稿 `.papershelf-draft.md` 恢复与外部修改 SHA-256 冲突检测及行级差异/三选一合并（`atomic_save_draft_recovery_and_external_conflict_merge`）、以及可配置版本历史间隔/上限/关闭开关与剪贴板图片按需写入 `assets/` 相对路径（`version_history_respects_interval_cap_and_disable_and_assets_paste`）。已部署入口 `PaperShelf-Native.exe`（SHA-256 `4E5CAFF75C3A217526B2723B870CA6684C53BD1877FA5A81833C7427F91892F1`，含笔记正文独立纵向滚动、HTML 注释隐藏、行内富文本、独立笔记字号 12–22px 设置、Markdown 编辑快捷键与 `Alt+S` PDF 区域截屏自动插图附页码链接）实库只读 `--smoke` 42 步全部通过，新增验证右栏“笔记”标签加载 Markdown、切换“源码/实时”模式保持 `!dirty`、配置导入导出兼容独立 `note_font_size` 且零写入实库。回退备份位于 `E:\论文书架\PaperShelf-Resources\rust\pre-v094-20261219010549`。未验证：在真实桌面可见窗口中 `Alt+S` 拖选 PDF 区域截屏落盘的清晰度与体验、独立调整笔记字号后的视觉观感、外部编辑器同时修改笔记触发三选一冲突卡片的桌面交互，以及大笔记长时连续输入的中文输入法体验。

## 2026-12-19 · v0.9.5 翻译（划词固定词卡、本地词典与术语优先、右栏独立翻译与全文 BabelDOC 队列）
42 项单元测试全部通过（0 编译告警），新增 3 项隔离单测覆盖：PDF 选区文本清洗（修复跨行连字符断词并保留真实复合连字符与 `$...$` 公式，`clean_selection_text_fixes_line_breaks_keeps_real_hyphens_and_formulas`）、术语库优先于本地 ECDICT 只读 SQLite 词典及常见词形还原（`glossary_overrides_ecdict_and_lemmatization_works`）、以及每篇论文翻译历史 100 条上限与全文译文 PDF 头/体积校验、1 版备份（`.papershelf-trans-bak\`）、原子替换与 `资料信息.json` `translations` 更新（`history_caps_at_100_and_full_translate_validation_backup_and_replace`）。已部署入口 `PaperShelf-Native.exe`（SHA-256 `51670D8ECD72F0AC8169B41CF6B6106B2320A5B9F680AA2AA437524BC83EEA65`，含浮动选区条自动双行换行防溢出、实机 `ecdict.db` `words(word, meaning)` 表高速主键查询适配，以及进程内 Windows SAPI COM 朗读与原生 WinHTTP 请求彻底消除 `powershell.exe` / `curl.exe` 子进程触发安全软件拦截）实库只读 `--smoke` 42 步全部通过，实测查询 `cortical` 命中本地词典并校验释义含“皮层”，且零写入实库。回退备份位于 `E:\论文书架\PaperShelf-Resources\rust\pre-v095-20261219015506`。未验证：在真实桌面可见窗口中 1–4 词固定词卡进程内 SAPI 朗读与火绒静默无弹窗表现、≥5 词调用本地 Codex CLI / OpenAI 兼容接口的实际在线译文质量、24 页样本调用本机 BabelDOC 端到端全文翻译的完整耗时与图表完整性，以及有活动全文翻译任务时关闭窗口触发“后台继续/暂停退出/取消退出”拦截弹窗的桌面交互。

## 2026-12-19 · v0.9.6 AI 与 Skill（浅色 Codex 风格侧栏、按需推理、VS Code 风格 `ai-models.json`、Skill 策略与可撤销笔记写入）
47 项单元测试全部通过（0 编译告警），新增 5 项隔离单测覆盖：Skill 索引与 `agents/openai.yaml` `policy.allow_implicit_invocation: false` 仅手动 `@skill` 触发、禁用技能绝不调用及按需读取正文（`skill_discovery_respects_openai_yaml_and_disabled_policy`）；上下文预算 70% 提醒与 85% 自动压缩（保留参数、页码来源、固定消息与最近 4 轮且不删改原始对话，`context_budget_70_reminder_and_85_auto_compress_preserve_pinned_and_history`）；AI 写笔记前落盘 `.papershelf-history\` 快照并一键撤销恢复原内容（`note_write_creates_snapshot_and_supports_undo`）；会话本地持久化、Markdown 导出与 `[第 N 页]`/`#page=N` 页码来源提取（`session_persistence_and_markdown_export_and_page_refs`）；以及 VS Code 风格 `ai-models.json` 自动初始化、自定义接口/模型解析、`api_key_ref` 关联 `auth.json` 与损坏 JSON 安全回退（`models_config_json_load_custom_provider_and_auth_ref`）。已部署入口 `PaperShelf-Native.exe`（SHA-256 `1DAD6635AB11B9FD031AACFD5223E4BF28A2A3F19FAE6E2A2C0D26046A07D40D`，含 `E:\论文书架\PaperShelf-Resources\native\ai-models.json` 外部 JSON 注册表、按服务商分组的模型下拉面板、打开即热重载与 `↻ 重载`、原生 `ShellExecuteW` 一键编辑 `ai-models.json` / `auth.json`）实库只读 `--smoke` 42 步全部通过，验证 `AI` 标签切换、页码来源解析与上下文预算状态计算，且离线阅读启动零推理进程、零写入实库。回退备份位于 `E:\论文书架\PaperShelf-Resources\rust\pre-v096-20261219092756`。未验证：在真实桌面可见窗口中点击“编辑 ai-models.json”后保存新接口并即时切换调用、连接本地 Codex CLI / OpenAI 兼容接口 / Ollama / LM Studio 的端到端真实流式问答体验、AI 实际写入笔记后的撤销卡片视觉与编辑器即时刷新、以及 `glossary-maintain` 模板勾选术语写入 `native/glossary-v1.json` 的桌面交互。

## 2026-12-19 · v0.9.7 元数据和分级（本地提取、5 学术源按需补全、手改保护与回滚、PDF/XLSX/CSV/JSON 分级目录导入与筛选排序）
52 项单元测试全部通过（0 编译告警），新增 5 项隔离单测覆盖：PDF 本地文本提取 DOI / arXiv / ISSN / 年份与置信度计算（`local_extract_doi_arxiv_issn_and_year`）；Crossref / OpenAlex / DBLP / arXiv / PubMed 五大在线学术源响应解析与 `manual_fields` 手改保护（`parse_five_online_sources_and_confidence_diff_protects_manual_fields`）；原子写入 `<paper_dir>\资料信息.json` `metadata` 字段保留其余字段及快照一键回滚（`apply_meta_and_rollback_preserves_other_json_fields`）；JSON / CSV / 纯 Rust RFC1951 XLSX 分级目录导入、差异预览、备份与回滚（`ranking_import_json_csv_xlsx_diff_and_rollback`）；以及 ISSN 精确 → 规范名 → 别名/模糊确认记忆 → 模糊候选匹配优先级与最新年份/发表年份切换（`ranking_match_priority_issn_canonical_alias_fuzzy_memory_and_year_mode`）。已部署入口 `PaperShelf-Native.exe`（SHA-256 `99FCD5B75B911A916B0FE5A5800C88B714BBE14E0697B50053DAAAC99A0518F0`，复用进程内原生 WinHTTP GET，零外部子进程）实库只读 `--smoke` 42 步全部通过，且零写入实库。回退备份位于 `E:\论文书架\PaperShelf-Resources\rust\pre-v097-20261219`。未验证：在真实桌面可见窗口中联网查询 Crossref / OpenAlex / DBLP / arXiv / PubMed 的实际响应耗时与匹配准确率、导入真实中科院/CCF 大体量 XLSX/PDF 分级表的解析耗时与视觉确认，以及存量低并发批量补全暂停/继续的端到端桌面交互。

## 2026-12-19 · v0.9.8 迁移与备份与热路径优化
56 项单元测试全部通过（0 编译告警），新增 3 项隔离单测覆盖内容寻址增量去重与排除规则（密钥/索引/模型/缓存）、4 恢复点裁剪与末点保护、便携导出与按类恢复到新空目录逐项 SHA-256 校验。同步优化 `NoteEditorState::parsed_blocks` 缓存、`modes[0]` 路径缓存与菜单渲染零磁盘扫描，移除 PDFium 无书签时的 40 页文本猜测回退，加宽右侧栏并加 `flex_wrap` 修复全屏文字越界。

## 2026-12-20 · v0.9.9 发布审查（独立 PDFium、隐私脱敏、依赖许可、拖放导入与同机发布性能）
58 项单元测试全部通过（0 编译告警），新增 `resolve_pdfium_dll_prefers_exe_sibling_over_legacy_venv` 与 `codex_launch_resolves_cmd_shim_node_script_and_explicit_path` 单测：
- **独立打包与干净环境验证**：`src/pdf.rs` 优先加载 `exe` 同目录 `pdfium.dll`；将仅含 `PaperShelf-Native.exe`（`20,428,800` 字节，SHA-256 `D4CA558B2DD7B5CD7A95D70B88F6A09F9D5A4383EF5C41EFAD9D6B3A8D36514F`）与 `pdfium.dll`（`7,835,648` 字节，SHA-256 `42D87F68957D745CE9377DFB1D8D63691E19082A7EC29FF421D22779D3142B29`）的独立目录清空 `PAPERSHELF_PDFIUM` 后执行实库只读 `--smoke`，42 步全部通过（`Smoke OK`，退出码 0，耗时 `12.2 s`）。
- **同机 `--release` 性能与资源实测**（隔离空库可见窗口）：窗口就绪 `200 ms`，空闲工作集内存 `78.6 MB`（私有字节 `117.6 MB`），1.5 秒空闲 CPU 累计 `46.9 ms`，发送关闭消息至进程退出 `61 ms`（退出码 `0`）。
- **隐私、许可与脱敏**：清理 `src/detail.rs` 与 `src/tab_menu.rs` 单测个人路径（`src/` 个人路径扫描命中 `0`），新增 `THIRD_PARTY_LICENSES.md`，重写无个人路径的 `README.md` 与默认 `--release` 的 `build.ps1`。同步完成 GPT-6 模型列表更新、Windows Codex CLI `.cmd`/非交互启动修复、主窗口系统文件拖放导入 PDF 与旧版 `.venv-translation` BabelDOC 自动识别。
- **未验证**：在另一台完全无开发环境的干净 Windows 机器上实机双击运行、长时间（数小时）连续翻页稳定性，以及真实桌面端 BabelDOC 24 页全文翻译耗时。
