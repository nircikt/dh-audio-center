# GitHub Actions — Release（Windows MSI + NSIS）

`release.yml` 是唯一的发布工作流：推一个 `v*` tag，就在 `windows-latest` 上构建
MSI 和 NSIS 两个安装包，创建同名 Release 并把安装包挂上去。

## 触发

| 方式 | 说明 |
|---|---|
| `push` tag `v*` | 主路径，tag 名即 Release 名 |
| `workflow_dispatch` | 必须把 `ref` 指到 tag：`gh workflow run release.yml --ref v0.2.1`（或 API `{"ref":"refs/tags/v0.2.1"}`）。从分支启动时 `github.ref` 是 `refs/heads/*`，会被 job 级 `if: startsWith(github.ref, 'refs/tags/v')` 直接跳过，不会建出名为 `main` 的错误 Release |

实测（本轮）：从 `main` 分支 dispatch 触发时，早期没有这条 `if`，`tauri-action` 用
`github.ref_name = main` 建出了 tag `main` + Release `main`。已删掉那次错误 Release 与
tag `main`，并加上 job 级 `if`；现在分支触发的运行会在 job 层面被跳过。

推 tag 的完整流程：

```bat
git tag v0.2.1
git push origin v0.2.1
```

删掉打错的 tag 再推（Release 需在页面上单独删）：

```bat
git tag -d v0.2.1
git push origin :refs/tags/v0.2.1
```

## Job 与步骤

- job id / name：`release` / `release-windows-msi-nsis`，`runs-on: windows-latest`
- 权限：`permissions: contents: write`（创建 Release、上传资产靠内置 token）
- 步骤（8 步）：
  1. `actions/checkout@v4`
  2. `actions/setup-python@v5`（Python 3.13，仅用于补两个被 gitignore 的资源）
  3. `dtolnay/rust-toolchain@stable`（target `x86_64-pc-windows-msvc`）
  4. `Swatinem/rust-cache@v2`（`workspaces: "src-tauri -> target"`）
  5. `python scripts/fetch_embedded_python.py` → 下载 CPython 3.13.7 embeddable 到
     `src-tauri/resources/bundle/python/`（34 个文件）
  6. `python scripts/gen_i18n.py --offline` → 生成 `app/data/i18n.json`（18 语言、
     383 条 `ui.*`、`displayNames` 齐全；不读厂商目录）
  7. `actions/setup-node@v4`（Node 20）
  8. `tauri-apps/tauri-action@v0`（`args: --bundles msi,nsis`）

本仓库没有 `package.json`，也没有 `@tauri-apps/cli` 依赖，所以 `tauri-action`
会自己 `npm install -g @tauri-apps/cli@v2`，然后执行 `tauri build --bundles msi,nsis`，
不经过 `npm run tauri`。

## 产物名

`<version>` 取自 `src-tauri/tauri.conf.json` 的 `version`（当前 `0.3.0`），不是 tag 名：

| 包 | 文件名 | 落地路径 |
|---|---|---|
| MSI | `DH-Audio-Center_<version>_x64_en-US.msi` | `src-tauri/target/release/bundle/msi/` |
| NSIS | `DH-Audio-Center_<version>_x64-setup.exe` | `src-tauri/target/release/bundle/nsis/` |

`_en-US` 来自 WiX 默认语言（`tauri.conf.json` 未设 `bundle.windows.wixLanguage`）。
同时上传的还有 tauri-action 顺手带的 `.msi.zip` / `.nsis.zip` / `.sig`（未配置签名时只有 zip）。

**打 tag 前先对齐版本号**：`src-tauri/tauri.conf.json`、`src-tauri/Cargo.toml`、`app/web/index.html` 关于页徽标
三处 `version` 一起改（当前 `0.3.0`），`cargo build` 会顺手更新 `Cargo.lock`；否则会出现「Release 叫 v0.3.1、安装包叫 0.3.0」的错位。

## Secrets

不需要任何自定义 secret。只用 GitHub 内置的 `GITHUB_TOKEN`（`${{ secrets.GITHUB_TOKEN }}`），
配合 `permissions: contents: write` 即可创建 Release 并上传资产。以后要签 MSI / 更新签名时
再补 `TAURI_SIGNING_PRIVATE_KEY` 一类变量。

## 和本地构建的等价关系

本地（README「运行」一节同款）：

```bat
python scripts\fetch_embedded_python.py
cargo tauri build --bundles msi,nsis
```

CI 里执行的是同一条 `tauri build --bundles msi,nsis`（由 tauri-action 的
`@tauri-apps/cli@v2` 调用），区别只有三点：

1. 不传 `--target`，Windows runner 默认就是 `x86_64-pc-windows-msvc`（与 `rust-toolchain` 的 target 一致）。
2. 省掉了 `fetch_embedded_python.py`（见下一节的前置条件）。
3. 多出 rust-cache 与 Release 上传。

CI 不改 `tauri.conf.json`：`bundle.resources` 里的 `../app/...`、`../scripts/...`、
`../docs/...`、`resources/bundle/python` 都是相对 `src-tauri/` 的仓库内相对路径，
在 checkout 出来的干净树里原样成立。

## 被 gitignore 的两个资源（已由工作流补齐）

`bundle.resources` 里有两条路径被 `.gitignore` 排除、干净 checkout 里不存在，
`tauri-utils` 的 `resources.rs::resource_from_path` 对字面路径缺失会直接报
`ResourcePathNotFound`。工作流用第 5、6 两步补出来：

| 资源键 | 谁生成 | 产物 |
|---|---|---|
| `resources/bundle/python` | `scripts/fetch_embedded_python.py` | `python-3.13.7-embed-amd64.zip` 解包，34 个文件 |
| `../app/data/i18n.json` | `scripts/gen_i18n.py --offline` | 394784 B，18 locale × 383 条 `ui.*` + `displayNames` |

离线 `i18n.json` 与本地带厂商译文的 `app/data/i18n.json`（765250 B）的差别只有
`strings` 里的 357 条厂商 XAML 键：离线时 `strings["en-US"]` 只有 12 条
`EN_VENDOR_FIX`、其余 17 个 locale 为空；`ui.*` 页面文案与语言列表完全一致。
本地在线模式（`python scripts/gen_i18n.py`，需 `D:\DAILING\UI\Resources\Language`）
输出与现有 `app/data/i18n.json` 逐字节相同（SHA-256 `4a30c836…5be01`）。

## 干净树演练（本地，未触发 Actions）

`work\_clean_tree_dryrun.py` 用 `git archive HEAD` 解出一份不带任何 ignored 文件的
干净树，依次跑上面两步：

```
ARCHIVE_FILES 42
BEFORE_PRESENT src-tauri/resources/bundle/python False
BEFORE_PRESENT app/data/i18n.json False
FETCH_RC 0 EMBEDDED_PYTHON_READY ...\src-tauri\resources\bundle\python https://www.python.org/ftp/python/3.13.7/python-3.13.7-embed-amd64.zip
GEN_RC 0 GEN_I18N_OK mode=offline locales=18 vendor_keys=0..12 ui_keys=383 bytes=394784
AFTER_PY_FILES 34
AFTER_I18N_BYTES 394784
RESOURCES_TOTAL 17 MISSING []
DRYRUN_OK
```

## 本地校验（不联网、不触发工作流）

```powershell
D:\tools\Python313\python.exe -X utf8 work\validate_release_yml.py
```

脚本用 `yaml.safe_load` 解析 `release.yml`，打印顶层 keys、job 名与 step 数量，
并断言触发方式、`permissions`、`runs-on`、`args`、`tagName`/`releaseName`、
`releaseDraft`、`prerelease` 等字段。
