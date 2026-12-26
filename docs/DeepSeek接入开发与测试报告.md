# DeepSeek 官方 API 接入开发与测试报告

2026-12-26 · `feature-add` · 基线 `cf2eef5` · 应用版本 0.2.10

**结论**　已实现官方预设，完成自动化回归、Windows 构建及本机启动检查。可按 [测试使用手册](./DeepSeek测试使用手册.md) 进行真实账户验收。本次未使用任何有效 API Key，成功鉴权、账户扣费、系统凭据实际回读和在线模型生成质量仍待验证。

## 产品行为

- 在设置中新增独立的 DeepSeek 官方入口和密钥申请链接。首次选择且没有可用默认模型时，表单预选“设为默认”。已有可用默认模型时保留原选择，用户可主动切换。
- 模型选项为 `deepseek-flash` 与 `deepseek-v4-pro`。Flash 额外探测图片能力，图片失败不阻断文本使用，Pro 跳过探测。依据 [官方模型清单](https://api-docs.deepseek.com/zh-cn/quick_start/pricing/) 和 [图片输入格式](https://api-docs.deepseek.com/zh-cn/guides/vision/)。
- 沿用默认模型调用流程，覆盖岗位匹配、岗位详情提取、招呼语、简历提取与对话、岗位简历覆盖分析、报告竞争力分析和面试准备。八项功能共享客户端，未逐项做付费验收。
- 连接测试与正式保存分离。浏览器演示明确标识模拟结果。桌面端沿用系统凭据服务，使用独立标识 `provider-deepseek`，不内置密钥。

## 实现与边界

| 位置                                                    | 变更                                                                                   |
| ------------------------------------------------------- | -------------------------------------------------------------------------------------- |
| `src/routes/settings/+page.svelte`、`src/lib/services/` | 界面、密钥入口、模型与思考选项、验证反馈、前后端适配器                                 |
| `src-tauri/src/deepseek.rs`、`provider_policy.rs`       | 官方预设与固定地址校验，拒绝错配的提供商 ID、模型、强度和 HTTP 选项                    |
| `src-tauri/src/llm.rs`、`providers.rs`                  | 构造官方请求，处理超时、空响应、截断和常见错误。官方非成功响应不回显原始错误体         |
| `src-tauri/src/db/migrations.rs`                        | 沿用启动时的预设整理逻辑，缺失才补入，重启保留已保存的默认服务。无新表，Schema 保持 11 |
| `src-tauri/src/assistant.rs`                            | DeepSeek 匹配缓存纳入模型、思考强度、温度和输出上限，保留其他服务原有缓存标识          |

请求由 Rust 发送至 [官方 Chat Completions 接口](https://api-docs.deepseek.com/zh-cn/)，使用 Bearer 鉴权和 [JSON Output](https://api-docs.deepseek.com/zh-cn/guides/json_mode/)。DeepSeek 使用 `max_tokens`，其他服务沿用 `max_completion_tokens`。读取最终 `message.content`，忽略推理文本，不自动重发失败请求。

为控制等待时间和测试成本，本应用显式默认关闭思考，输出上限默认 8192，单次请求超时 180 秒。可选 low、high、max，开启时不发送 temperature。参数规则见 [官方思考模式说明](https://api-docs.deepseek.com/zh-cn/guides/thinking_mode/)。

## 验证记录

| 项目                   | 本次结果              | 核验内容                                                                                                 |
| ---------------------- | --------------------- | -------------------------------------------------------------------------------------------------------- |
| 前端 Vitest            | 42 个文件，155 项通过 | 新增预设切换、固定地址、申请链接、密钥隔离、保存失败、默认模型及浏览器模拟测试                           |
| Rust Cargo             | 95 项通过，0 失败     | 请求头和 JSON 请求体、模型能力、非法配置拦截、异常响应、旧库补入、默认服务重启保持、明文不入库及清除引用 |
| Svelte 检查、ESLint    | 通过                  | 0 个类型错误和警告，lint 通过                                                                            |
| 生产前端构建           | 通过                  | 生成静态资源。原有路由回退配置提示会覆盖预渲染的 index.html                                              |
| Windows x64 本地测试版 | 通过                  | 可执行文件内嵌本次设置页资源。内置启动自检退出码 0，数据库 Schema 11，Python 3.13.6 响应 ping            |
| 预设落库               | 通过                  | 只读核对本机新建数据库，存在未验证的 DeepSeek Flash 预设和官方地址                                       |
| 官方接口连通性         | 符合预期              | 单独向官方地址发送不带密钥的最小请求，得到 HTTP 401。此项仅验证网络与未认证响应                          |

本轮前端和 Rust 合计 **250 项测试通过**。Python 源码未改动，接入前的 89 项通过记录未计入本轮。未进行 macOS 构建、正式安装包签名、在线付费生成或人工 UI 全流程验收。

## 本地构建说明

测试版位于 `src-tauri/target/debug/ai-job-app.exe`，为本机调试构建，使用生产前端和正式版提供商筛选规则。它依赖同目录 WebView2Loader 及项目内 Python 环境。构建产物由 Git 忽略，清理 target 后需重新构建。仓库未新增运行时依赖，没有修改全局工具链或锁文件。

本机使用 Node 24.24.0、Rust stable 1.100.1 GNU、Python 3.13.6 和 uv 0.14.0，与 README 的部分固定版本不同。MinGW 编译 SQLite 时临时指定 `LIBSQLITE3_FLAGS=-D_WIN32_WINNT=0x0A00`。本机临时编译包装器只对工作区 cdylib 增加 `-Wl,--exclude-all-symbols`，规避 GNU 链接器自动导出符号超限。包装器位于忽略目录，不属于产品代码。其他环境请优先使用 README 工具链。

## 回退

在设置里选回原有服务，设为默认后验证并保存。无需删除岗位、回滚数据库或清除所有密钥。若要停用单独的测试 Key，可到官方平台撤销。
