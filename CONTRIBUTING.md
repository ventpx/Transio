# 贡献与审核指南 / Contributing and review

[提交问题 / New issue](https://github.com/ventpx/Transio/issues/new/choose) · [搜索问题 / Search issues](https://github.com/ventpx/Transio/issues?q=is%3Aissue) · [浏览 PR / Browse PRs](https://github.com/ventpx/Transio/pulls) · [开发与打包 / Development and packaging](docs/development.md)

**中文或英文任选一种即可。** 模板提供双语提示，无需重复填写。每个 Issue 聚焦一个问题，每个 PR 尽量只包含一项可独立审核的改动。

**Use either Chinese or English.** The prompts are bilingual, and one response is enough. Keep each issue focused on one problem and each PR focused on one independently reviewable change.

## 提交问题 / Filing an issue

先搜索开放和已关闭的 Issue。如果已有相同问题，请在原帖补充新的复现条件、版本或示例。新建时保留标题前缀，简要说明触发条件和现象。

Search open and closed issues first. If someone has reported the same problem, add new reproduction details, versions or examples there. For a new issue, keep the title prefix and summarize the trigger and outcome.

| 表单 / Form | 自动标签 / Label | 建议提供 / What to include |
| --- | --- | --- |
| [缺陷报告 / Bug report](https://github.com/ventpx/Transio/issues/new?template=01-bug.yml) | `bug` | 系统与应用版本、最短复现步骤、实际和预期结果 / OS and app versions, minimal steps, actual and expected behavior |
| [功能建议 / Feature request](https://github.com/ventpx/Transio/issues/new?template=02-feature.yml) | `enhancement` | 使用场景、当前困难、可验证的目标 / Use case, current limitation and a testable outcome |
| [文档与翻译 / Documentation and localization](https://github.com/ventpx/Transio/issues/new?template=03-documentation.yml) | `documentation` | 页面链接或界面位置、错误或遗漏 / Page link or UI location and what is wrong or missing |
| [使用咨询 / Usage question](https://github.com/ventpx/Transio/issues/new?template=04-question.yml) | `question` | 目标、运行环境、已尝试的方法 / Goal, environment and what you tried |

**保护隐私。** 请用虚构文本或公开图片复现。检查截图、日志、请求头和链接参数，移除 API 密钥、令牌、个人路径和私人译文。请勿公开上传完整配置、受限词典文件或未披露的漏洞细节。

**Protect private data.** Reproduce with sample text or public images. Check screenshots, logs, headers and URL parameters for API keys, tokens, personal paths and private translations. Keep full configurations, restricted dictionary files and undisclosed vulnerability details out of public posts.

## 提交改动 / Opening a pull request

1. 大范围改动、新服务或不兼容的接口调整，建议先开 Issue 讨论范围和验收方式。小修复和文档改动可直接提交 PR。<br>
   For substantial changes, new providers or breaking API changes, discuss scope and acceptance criteria in an issue first. Small fixes and documentation changes can go straight to a PR.
2. 从最新的 `main` 创建分支。没有写权限时先 Fork。建议使用 `fix/ocr-position` 这样的分支名，并把无关重构拆开。<br>
   Branch from the latest `main`, forking first if you lack write access. Use a descriptive branch name such as `fix/ocr-position` and keep unrelated refactors separate.
3. 提交和 PR 标题建议沿用 `type(scope): summary`，例如 `fix(desktop): 截图后按窗口偏好定位`。常用类型包括 `fix`、`feat`、`docs`、`test`、`refactor` 和 `ci`。<br>
   Use `type(scope): summary` for commit and PR titles when practical, for example `fix(desktop): respect window placement after capture`. Common types include `fix`, `feat`, `docs`, `test`, `refactor` and `ci`.
4. 向 `main` 提交 PR。尚未准备好审核时可先开 Draft。完整解决某个 Issue 时在正文写 `Closes #123`，仅相关时写 `Refs #123`，替换为实际编号。<br>
   Target `main`. Open a draft for work in progress. In the PR body use `Closes #123` for a full resolution or `Refs #123` for related work, replacing the number with the actual issue.
5. 按模板说明改动、验证和风险。回应审核意见时，说明改了什么或保留原方案的原因，完成后请求复审。<br>
   Fill in the changes, verification and risks. Respond to review comments with the change you made or the reason for keeping the original approach, then request another review.

## 验证改动 / Verifying changes

Rust 代码改动请在仓库根目录使用稳定版 Rust 运行适用的检查。只改文档或表单时，检查链接、示例和 YAML 即可。写明通过、失败及因环境限制未执行的项目。

For Rust changes, run the applicable checks from the repository root with stable Rust. For docs or forms alone, check links, examples and YAML. Report what passed, what failed and what your environment prevented you from testing.

```sh
cargo fmt --all --check
cargo clippy --locked --workspace --all-targets -- -D warnings
cargo test --locked --workspace
```

| 改动范围 / Scope | 额外验证 / Additional checks |
| --- | --- |
| 窗口、快捷键、OCR / Windows, shortcuts, OCR | 说明系统版本、权限和显示器布局，验证成功、取消和失败路径。 / Record the OS, permissions and monitor layout. Check success, cancellation and failure. |
| 服务、模型、HTTP / Providers, models, HTTP | 使用脱敏样例，检查超时、鉴权失败、限流和不支持的能力。 / Use sanitized examples and check timeouts, authentication failures, rate limits and unsupported features. |
| 设置、界面与资源 / Settings, UI and assets | 检查旧配置、中英文文案和浅色深色主题，注明新增资源的来源和许可。 / Check existing settings, both languages and light and dark themes. Document the origin and license of new assets. |

## 维护者审核 / Maintainer review

| 阶段 / Stage | 操作 / Action |
| --- | --- |
| 分流 / Triage | 核对分类标签。重复问题使用 `duplicate` 并链接原帖。缺信息时列出具体缺项。 / Verify the label. Mark duplicates with `duplicate` and link the original. Ask for specific missing details. |
| 确认范围 / Scope | 记录复现结果或验收条件。适合协作的任务标记 `help wanted`，边界清晰且有入门指引的任务可加 `good first issue`。 / Record reproduction results or acceptance criteria. Use `help wanted` for open work and `good first issue` for well-scoped tasks with guidance. |
| 审核 / Review | 对照关联问题、测试结果和适用的检查，区分必须修复的问题与可选建议。 / Compare the diff with the issue, test evidence and applicable checks. Separate blocking concerns from suggestions. |
| 合并与关闭 / Merge and close | 确认阻塞问题已处理，核对自动关闭的 Issue。部分完成时保留未完成项，关闭时说明原因或验证方式。 / Resolve blockers and verify which issues will close. Keep partial work open and explain the resolution or how to verify it when closing. |
