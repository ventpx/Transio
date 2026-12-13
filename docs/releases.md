# 发布正式版与预览版 / Stable and preview releases

[所有版本 / All releases](https://github.com/ventpx/Transio/releases) · [构建记录 / Workflow runs](https://github.com/ventpx/Transio/actions/workflows/rust-desktop.yml) · [本地打包 / Local packaging](development.md)

仅向 GitHub 推送新版本标签时运行发布流程。普通分支推送、提交 PR 和合并均不会触发。标签应指向已审核、包含发布工作流的提交。请逐个推送标签。

The release workflow runs when a new version tag is pushed to GitHub. Branch pushes, PRs and merges do not trigger it. Tag a reviewed commit that includes the workflow. Push one tag at a time.

| 渠道 / Channel | 标签示例 / Example tag | 发布效果 / Result |
| --- | --- | --- |
| 预览版 / Preview | `v0.2.0-preview.1` | 公开的 Pre-release，常规更新检查会跳过它。 / Public prerelease, skipped by regular update checks. |
| 正式版 / Stable | `v0.2.0` | 发布为 Latest，面向所有用户。 / Published as Latest for all users. |

预览版序号从 1 开始递增，各段数字不带前导零。预览版和正式版共用应用标识与本地设置。预览版适合公开测试，请勿打包私人配置或密钥。

Start preview numbers at 1 and increment for each build. Use no leading zeros. Both channels share the application identifier and local settings. Preview builds are public, so keep credentials and private configuration out of the package.

## 发布预览版 / Publish a preview

以下示例从远程 `main` 选择提交。核对提交哈希并替换示例版本号。最后一条命令会实际触发发布。

This example selects a commit from remote `main`. Check the commit hash and replace the example version. The final command triggers publication.

```sh
git fetch origin main --tags
git log -1 --oneline origin/main
git tag -a v0.2.0-preview.1 origin/main -m "Transio 0.2.0 Preview 1"
git push origin refs/tags/v0.2.0-preview.1
```

## 发布正式版 / Publish a stable release

测试通过后，给同一提交打正式标签。即使此时 `main` 已前进，也能发布已验证的代码。如需修改代码，先发布下一个预览版。直接发布正式版时，可将下方的预览版引用换成已审核的提交哈希。

After testing, tag the same commit for the stable release, even if `main` has advanced. If the code changes, test the next preview first. For a direct stable release, replace the preview reference below with a reviewed commit hash.

```sh
git fetch origin --tags
git tag -a v0.2.0 'v0.2.0-preview.1^{commit}' -m "Transio 0.2.0"
git push origin refs/tags/v0.2.0
```

## 产物与验证 / Downloads and checks

三个平台均通过检查和打包后，工作流会上传以下文件、生成发布说明，并附上 `SHA256SUMS`。每个包均包含桌面应用和独立 HTTP 服务。

Once all three builds pass, the workflow uploads the following files, generates release notes and attaches `SHA256SUMS`. Each package includes the desktop app and standalone HTTP server.

| 平台 / Platform | 文件 / File |
| --- | --- |
| Windows x86-64 | `Transio-<tag>-windows-x86_64.exe` |
| Ubuntu / Debian amd64 (glibc 2.39+) | `Transio-<tag>-linux-x86_64.deb` |
| macOS Apple Silicon | `Transio-<tag>-macos-arm64.dmg` |

升级前请先退出 Transio。Windows 运行安装向导，macOS 将应用拖到「应用程序」，Ubuntu 和 Debian 使用系统软件安装器打开 DEB。安装方法见[使用指南](usage.md)。

Quit Transio before upgrading. Run the Windows installer, drag Transio into Applications on macOS, or open the DEB with your system package installer on Ubuntu or Debian. See the [user guide](usage.md) for details.

在下载目录校验文件。macOS 和 Linux 可将校验命令的输出与 `SHA256SUMS` 对照，Windows 可在 PowerShell 中使用 `Get-FileHash`。

Verify downloads against `SHA256SUMS`. Run the command for your platform in the download directory and compare the resulting hash.

```sh
# macOS
shasum -a 256 Transio-v0.2.0-macos-arm64.dmg
# Linux
sha256sum Transio-v0.2.0-linux-x86_64.deb
```

```powershell
Get-FileHash -Algorithm SHA256 .\Transio-v0.2.0-windows-x86_64.exe
```

## 权限与重试 / Permissions and retries

- 仓库需启用 GitHub Actions。工作流使用内置 `GITHUB_TOKEN`，只有发布任务请求 `contents: write`。默认无需个人令牌。<br>
  Enable GitHub Actions. The workflow uses the built-in `GITHUB_TOKEN`. Only the publish job requests `contents: write`. No personal token is normally needed.
- CI 的 macOS 包采用临时签名，未做 Apple 公证。Windows 包未做代码签名。系统可能提示验证发布者。<br>
  CI uses ad hoc signing on macOS without Apple notarization. Windows packages are unsigned. The OS may prompt you to verify the publisher.
- 构建失败时查看 Actions 日志。环境或网络故障可选择 **Re-run failed jobs**。修改代码后请创建新标签，避免移动已推送的标签。<br>
  Check the Actions logs for failures. Use **Re-run failed jobs** for transient failures. After code changes, create a new tag and keep pushed tags unchanged.
- 同名发布或草稿已存在时，流程会停止。若上传中断，先检查草稿和附件，确认是废弃草稿后再删除并重试。已公开的版本应使用新版本号修正。<br>
  An existing release or draft stops publication. After an interrupted upload, inspect the draft and its files. Remove only a confirmed abandoned draft before retrying. Publish corrections to public releases under a new version.
