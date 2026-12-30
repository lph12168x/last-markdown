# Last Markdown 回归指南

每次修改先跑离线套件。影响渲染、目录和交互时追加桌面套件。涉及 SSH、工作区或发布时，在 Windows 测试机运行完整套件，并核对本次改动涉及的人工用例。开发以 Ubuntu 源码为准，Windows 使用相同版本的源码与锁文件。

## 目录结构

测试集中在本目录。下面的命令在项目根目录运行。

| 路径 | 用途 |
| --- | --- |
| [unit/](unit/) | 按被测模块拆分的单元测试和应用内部回归用例，例如 [app_regression.rs](unit/app_regression.rs)、[document.rs](unit/document.rs)、[view.rs](unit/view.rs) |
| [desktop.rs](desktop.rs)、[electron_markdown.rs](electron_markdown.rs)、[workflows.rs](workflows.rs)、[sftp_workflows.rs](sftp_workflows.rs) | Cargo 自动发现的四个集成测试目标 |
| [support/app.rs](support/app.rs) | 测试专用的应用操作和异步回包辅助方法 |
| [support/probe.rs](support/probe.rs) | 供真实窗口测试和发布程序的 --bench 模式共用的采样逻辑 |
| [regression.py](regression.py) | 格式检查、Clippy、离线测试和可选集成测试的统一入口 |

单元测试通过对应业务模块的 `#[cfg(test)]` 和 `#[path]` 声明载入，保留私有成员访问权限及原有测试名称。新增同类用例可写在 unit 下相应文件中。新增独立集成测试可以直接放在 tests 目录的顶层。

## 运行入口

需要稳定版 Rust、rustfmt、Clippy、Git 和 Python 3.9 以上版本，脚本只依赖 Python 标准库。Windows 项目内已有 .toolchain 时会自动使用其中的 Rust 和 MinGW。Linux 无显示器时请安装 xvfb、xauth、Mesa 和字体包。Ubuntu 的测试环境使用 fonts-noto-cjk、fonts-noto-core 及 fonts-dejavu-core。脚本自动使用 Xvfb。脚本不使用个人编辑器配置。首次编译可能需要下载 Cargo 依赖。

~~~sh
python3 tests/regression.py
python3 tests/regression.py --desktop --keep
~~~

Windows PowerShell 使用 python。下面完整示例中的三个变量应分别指向已授权的 user@host、该账号下专用的现有临时目录、受控版本的 PCIe 手册绝对路径。SSH 使用本机已有的 OpenSSH 密钥或代理和端口 22。命令行不需要密码。

~~~powershell
python tests/regression.py --desktop --keep --ssh $env:LAST_MD_TEST_SSH --scratch $env:LAST_MD_TEST_DIR --pcie $env:LAST_MD_TEST_MANUAL
~~~

- 默认运行格式检查、Clippy 严格检查、Release 离线单元与集成测试。命令成功返回 0，失败返回非零值。不会自动重试。
- 加 --desktop 启动原生窗口，使用自动生成的样本。图片、章节和手册来源均在临时目录内创建或读取，无需下载。
- 加 --ssh 和 --scratch 执行远程读写测试。仅在指定目录下创建本次独有的临时条目，检查新建、冲突、只读、清空、断开和清理。使用空测试目录，禁止指向真实工作文档。中断后检查残留的测试文件。
- 加 --pcie 启用指定版本远程手册的只读验证，必须同时提供 SSH 参数。没有手册时仍可跑其余套件。手册内容不入库。
- 默认测试 Cargo 当次构建的原生程序。核验交付件时追加 --exe dist/Last-Markdown-Rust.exe。此参数只替换窗口测试进程。核对交付文件与 target/release/last-markdown.exe 的哈希，避免对旧程序做出结论。
- 每次运行在 target/regression/run-* 写入 run.log。--keep 另外保留各场景的标准错误、JSON、目录和截图。截图及目录可能包含内部文档信息，只在本地保存，不能提交。当前窗口探针启动子进程上限为 90 秒。
- 原始 Cargo 汇总按测试目标分别计数。首轮中忽略的桌面和网络用例由脚本按选项显式执行，检查脚本末行 PASS 和三组启用标志。直接执行 cargo test 时显示 ignored 属于预期。

## 套件与源码

| 范围 | 当前用例 | 覆盖与判据 |
| --- | ---: | --- |
| tests/unit/document.rs、backend.rs、sftp.rs、settings.rs | Windows 23，Linux 24 | 目录、锚点、源行、布局、并发写入、SSH 参数、SFTP 解析与凭据排除。Linux 另测 OpenSSH 子系统 |
| tests/unit/ 下的应用单元及跨模块测试 | Windows 97，Linux 98 | 自动明暗模式、Linux 桌面门户、临时标签复用与双击固定、明暗配色记忆、切色时的编辑缓存和阅读位置、目录页滚动、编码锚点点击、清空筛选、表格字形、字形预加载上限、原生输入、连续跨行编辑、工具栏、中文跳转、重复查找、会话、保存失败、历史、工作区、窄窗口、多仓库及 Git 差异 |
| tests/electron_markdown.rs | 13 | 继承旧版 7 组断言，增加双编号图注、提示容器、链接、智能标点及内联 HTML |
| tests/workflows.rs | 15 | 真实临时文件、UTF-8、冲突、旧版三种配置目录、端口与根歧义、edit 键迁移、暂存及工作区 |
| tests/desktop.rs 的 desktop_ 用例 | 6 | 原生窗口系统主题、单文件与多文件标签、滚轮、八套配色的正文和侧栏像素、设置、富文本、深色 SSH 窗口、535 章生成手册和跨模式切换 |
| tests/unit/backend.rs、workspace.rs、git_ui.rs 的 ssh_ 用例 | 4 | 真实 SSH、本机和远端隔离、远程选择与重连、独立仓库中的暂存、提交、差异和分支切换 |
| tests/sftp_workflows.rs | 1 | 仅 SFTP 的远端临时文件、特殊路径、内容比较、重命名及清理 |
| tests/desktop.rs 的 pcie_reference_manual_over_ssh | 1 | 三轮性能、正文目录页与右栏独立滚动、窄屏定位、SSH 目录选择器及目录摘要 |

Windows 离线 148 项，开启桌面、真实 SSH 与 SFTP 及 PCIe 手册后共 160 项。Linux 离线 150 项，加入桌面后共 156 项。各平台独立计数。Linux 的本机 SFTP 往返测试依赖 `/usr/lib/openssh/sftp-server`。缺少该文件时用例会提前返回，Cargo 仍计为通过。SSH 测试要求临时目录可写、系统 OpenSSH 与对端 Git 可用，SFTP 保存需要服务端提供 posix-rename@openssh.com。CI 仅执行通用测试及 Ubuntu 桌面回归。

### 快速定位

~~~sh
cargo test --locked --lib document::
cargo test --locked --bin last-markdown app_regression
cargo test --locked --test electron_markdown
cargo test --locked --test workflows
cargo test --locked --release --test desktop desktop_ -- --ignored --test-threads=1 --nocapture
~~~

最后一条需要图形会话。使用 --test-threads=1 避免多个图形进程争用显示资源。直接运行 Cargo 不包含脚本末尾的目录 SHA-256 校验。

## 性能与定位标准

1. 首先记录 Windows 显示刷新率、缩放、远端路径及机器负载。以相同 Windows 测试机、Release 配置和相近网络环境对比。30 Hz 等低刷新率、远程桌面限帧和虚拟机软件渲染会影响分位数，不能与 Windows 实机直接混用。
2. 固定手册共 18,642 行、535 个数字章节。独立规则排除常见图表前缀，编号不得重复。末章为 11.3，首行为 14884。脚本将三轮普通测试和一轮窄屏测试的整个目录文件与已审阅的 SHA-256 比对。手册修订时先复核正文、编号、图表和预期行号，再有记录地更新断言和摘要。
3. 每轮执行 155 帧滚动条拖动、155 帧连续阅读、155 帧章节跳转。连续阅读经过手册开头至少 80 个不同内容块时，右栏滚动偏移保持不变，且不提前高亮正文标题。最高滚动比例超过 99%，至少 100 个有效拖动样本，随后回顶。不得出现空白视口。末章目标、落点与高亮一致。滚轮 1 倍约 40、默认 3 倍约 120 逻辑像素，触控板与缩放另有单元测试。
4. 三轮无截图测试均要求首次视口排版小于 1,000 ms、各阶段 P95 小于 25 ms、超过 50 ms 的间隔为零。排版时间从请求发起算起，不含显示器呈现。间隔包含 vsync、图形驱动与系统调度。检查 slow 数组中的帧号、间隔和 UI 用时，对照 atlas 变化。出现孤立长帧时保留失败日志后独立复测，不用复测结果覆盖第一次记录。
5. 截图轮单独统计。第 469 至 476 帧检查首行、块号、当前章节、目录高亮以及真实可见内容数。生成手册保留足够尾部空间以检查精确对齐。另有文末用例检查滚动受限时目标文字的实际绘制位置。截图仅与窗口状态及像素检查组合使用，不等价于全部控件可用。

## 需要人工验收的场景

在独立测试目录、测试账号或临时仓库中操作。记录版本、平台、输入、期望与实际结果。表中用例需按次执行，不能把下表当成已通过的自动化测试。

| 编号 | 操作 | 预期 |
| --- | --- | --- |
| M01 | 在本机分别按 Ctrl+O、Ctrl+Shift+O，先取消再选择含空格和中文的目录及多个文件。拖入文件夹。 | 路由正确，取消保留当前状态，多次打开同文件不会重复建标签。 |
| M02 | 浅、深主题分别打开登录框。输入 IP、用户名、端口，切换焦点后清空。 | IP、选区、提示和光标可读，密码不明文显示。 |
| M03 | 用密码、加密私钥、代理分别连接测试主机，尝试错误凭据后重试。 | 失败有提示，不切换旧工作区。重连后可浏览，退出后凭据不会写入配置。 |
| M04 | 本机和两台测试主机同时打开同名文件。切换主机、标签和根，悬停路径，另存副本并取消一次。 | 状态栏对应当前标签，打开入口跟随选中位置。各文件只写入自己的标志，取消不改变内容。 |
| M05 | Windows 输入法组合输入中文、emoji，复制、粘贴、撤销、切换源码页、应用或取消段落编辑并重开。 | 未提交的组合文本不会重复，其他页字节与换行保持，撤销不会跨文档。 |
| M06 | 用 100%、125%、150% 缩放和窄窗口查看长文件名，拖动两侧栏，切换主题、F11 和快捷键。 | 活动标签可见，手册标识可区分，弹窗按钮可用，正文无重叠，标题高亮随内容滚动。 |
| M07 | 通过 SSH 打开测试仓库，修改、暂存、检查差异、取消暂存、提交临时分支并切换。 | 状态与远程 Git 输出一致，操作不影响其他仓库，脏标签阻止切换，不推送。 |
| M08 | 远端读取、写入时断开测试网络再恢复。尝试退出、刷新和重连。 | 失败可识别，不能错误提示保存成功，旧回包不能覆盖后续选择。记录连接未结束时的等待时长。 |
| M09 | 在测试配置中重启并恢复本机和远端混合会话，删除其中一个样本后再次恢复。 | 正常项能恢复，未成功项得到提示。核对顺序、活动标签和位置，失败不能抹掉其他项。 |
| M10 | 打开包含 PNG、SVG、Mermaid、嵌套列表和表格的手册，检查两种主题、缺图及慢图片加载。 | 资源加载前后跳转定位稳定，错误可读。对照移植清单记录样式差异。 |

## 新版手动补充用例

| 编号 | 操作 | 预期 |
| --- | --- | --- |
| M11 | 选择跨原第 160 行的多行文本，切换标题、引用和加粗，撤销，再保存并重开。 | 选区、中文边界和未改行的换行保持正确。分段和连续可切换。 |
| M12 | 分别移除本机目录、文件、同一主机不同端口的连接，再清空并重启。 | 已打开的文档与工作区不受影响。已清空的记录不因断开重建。 |
| M13 | 同一主机分别使用普通 SSH 和仅 SFTP 登录，打开相同绝对路径并断开其中一个。 | 两种连接的文件彼此独立。没有原子替换能力的服务端拒绝危险覆盖。 |
| M14 | 在隔离的 Windows 账户运行安装向导、从开始菜单启动、卸载。 | 仅移除安装文件、快捷方式及当前用户卸载项。配置和用户文档保留。 |

[移植清单](../docs/electron-parity.zh-CN.md)记录各组差异。新增用例应先复现问题，同时保留大文档基准、文件安全和连接隔离断言。
