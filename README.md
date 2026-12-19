<div align="center">

<img src="public/logo.svg" alt="DataMedia Logo" width="88" height="88" />

# DataMedia Desktop

**高性能、本地引擎驱动的桌面端片源工作台**

基于 **Tauri v2 + React 19 + Rust** 构建的跨平台桌面应用，集片源浏览、关键词检索、分享链接识别、多线程断点续传下载与本地 FFmpeg 无损合集于一体。

[![Tauri v2](https://img.shields.io/badge/Tauri-v2-24C8DB?logo=tauri&logoColor=white)](https://v2.tauri.app/)
[![React 19](https://img.shields.io/badge/React-19-61DAFB?logo=react&logoColor=black)](https://react.dev/)
[![Rust Workspace](https://img.shields.io/badge/Rust-Workspace-CE422B?logo=rust&logoColor=white)](https://www.rust-lang.org/)
[![Open Core](https://img.shields.io/badge/License-Open--Core%20(AGPLv3%20%2F%20MIT%2FApache--2.0)-7C3AED)](LICENSE)

[官网](https://www.geodatamedia.com) · [下载最新版](https://github.com/geodatamedia/datamedia-desktop/releases/latest) · [产品预览](#产品预览) · [核心特性](#核心特性) · [架构与协议](#架构与开源许可) · [本地开发与构建](#本地开发与构建) · [合规声明](#合规与免责声明)

</div>

---

## 产品预览

> 全新 **Studio** 工作台视觉设计，支持浅色 / 深色双主题切换，本地 Rust 引擎与 FFmpeg 随时待命。

<table>
  <tr>
    <td align="center" width="50%">
      <img src="docs/screenshots/home.jpg" alt="DataMedia 首页工作台" width="100%" />
      <br />
      <strong>首页工作台</strong> — 本地引擎状态指示与核心能力快捷入口
    </td>
    <td align="center" width="50%">
      <img src="docs/screenshots/feed.jpg" alt="片源推荐与榜单" width="100%" />
      <br />
      <strong>片源推荐</strong> — 自定义云端榜单、分类筛选与选集抽屉
    </td>
  </tr>
  <tr>
    <td align="center" width="50%">
      <img src="docs/screenshots/search.jpg" alt="片源检索" width="100%" />
      <br />
      <strong>片源搜索</strong> — 关键词与热门标签快速定位目标作品
    </td>
    <td align="center" width="50%">
      <img src="docs/screenshots/link-parse.jpg" alt="分享链接识别" width="100%" />
      <br />
      <strong>链接解析</strong> — 粘贴分享链接或直链地址直达分集列表
    </td>
  </tr>
</table>

---

## 核心特性

- **原生效能桌面体验**
  基于 **Tauri v2** 与 **Rust** 构建，提供低内存占用的原生窗口与快速冷启动体验；支持 **浅色 / 深色** 双主题以及全链路系统 / 手动 HTTP·SOCKS5 代理配置。
- **可插拔片源与链接协议**
  客户端本身不内置任何硬编码片源或抓取策略，而是通过标准化的 HTTP/JSON 接口对接外部自建网关与数据源服务（详见 [docs/SOURCE_PROTOCOL.md](docs/SOURCE_PROTOCOL.md)）。
- **Rust 多线程断点续传引擎**
  自研 `dm-download` 任务调度与分片下载引擎，支持队列并发控制、HTTP Range 断点续传、超时重试，以及按调用方显式密钥参数执行本地 **AES-128-CTR** 流式媒体解密与校验。
- **本地 FFmpeg 无损合集**
  内置跨平台 FFmpeg / FFprobe sidecar 启动与管理机制，在本地完成多集 MP4 文件的零重编码快速拼接与元数据写入，全程无需云端转码等待。
- **本地 SQLite 持久化与平滑迁移**
  `dm-db` 负责本地任务状态、历史记录、设置与会话数据的 SQLite 持久化，内置事务化版本迁移（支持旧版库自动升级及高版本 schema 保护）。

---

## 架构与开源许可

本仓库采用 **Open-Core 双轨开源许可**：底层 Rust 核心库采用宽松开源协议便于生态复用，桌面应用壳层采用 **AGPL-3.0-only** 保护衍生作品反馈，同时保留商业授权选项。

| 目录 | 定位与职责 | 许可证 |
| :--- | :--- | :--- |
| [`crates/dm-core`](crates/dm-core) | 通用类型定义、错误码与公共接口模型 | [`MIT OR Apache-2.0`](crates/LICENSE-MIT) |
| [`crates/dm-db`](crates/dm-db) | SQLite 存储引擎与事务化版本迁移 | [`MIT OR Apache-2.0`](crates/LICENSE-MIT) |
| [`crates/dm-net`](crates/dm-net) | HTTP/SOCKS5 代理与网络请求底层封装 | [`MIT OR Apache-2.0`](crates/LICENSE-MIT) |
| [`crates/dm-download`](crates/dm-download) | 多线程分片下载、任务队列与本地 AES-CTR 解密器 | [`MIT OR Apache-2.0`](crates/LICENSE-MIT) |
| [`src/`](src) | React 19 + TypeScript + Ant Design 桌面交互界面 | [`AGPL-3.0-only`](LICENSE) |
| [`src-tauri/`](src-tauri) | Tauri v2 壳层命令、系统对话框与本地 FFmpeg 合并调用 | [`AGPL-3.0-only`](LICENSE) |

关于底层核心库许可细则请参阅 [crates/LICENSE-MIT](crates/LICENSE-MIT) 与 [crates/LICENSE-APACHE](crates/LICENSE-APACHE)；桌面端壳层完整条款见根目录 [LICENSE](LICENSE)（AGPL-3.0-only）。如需在专有闭源场景下基于桌面端壳层进行商业分发或二次封装，请联系项目维护者获取商业授权。

---

## 本地开发与构建

### 1. 环境准备

- **Node.js** `>= 18`（推荐 `20 LTS`）
- **Rust 工具链**（`stable` + Cargo）
- **平台构建依赖**：参考 [Tauri v2 Prerequisites](https://v2.tauri.app/start/prerequisites/)（macOS Xcode Command Line Tools、Windows WebView2 / MSVC Build Tools、Linux WebKitGTK）。

### 2. 安装前端依赖

```bash
npm install
```

### 3. 准备 FFmpeg / FFprobe Sidecar

桌面端本地音视频探测与合集功能依赖 `extraResources/` 目录下的 FFmpeg / FFprobe 二进制（`darwin/<arch>/`、`linux/<arch>/`、`ffmpeg.exe` / `ffprobe.exe`）。开发环境提供了自动下载与校验脚本（运行 `npm run desktop` 时亦会自动按当前平台初始化）：

- **macOS**：
  ```bash
  npm run setup:mac          # 当前架构（Apple Silicon / Intel）
  # 或指定架构：
  npm run setup:mac:arm64
  npm run setup:mac:x64
  npm run setup:mac:all      # 通用构建同时准备 arm64 与 x64
  ```
- **Windows**：
  ```bash
  npm run setup:win
  ```
- **Linux**：
  ```bash
  npm run setup:linux        # 当前架构（x64 / arm64）
  # 或指定架构：
  npm run setup:linux:x64
  npm run setup:linux:arm64
  ```

### 4. 配置网关地址（可选）

客户端通过后端网关获取榜单、搜索与解析能力，可通过构建时环境变量指定自建服务地址：

- `VITE_API_BASE`：前端构建时写入的接口根地址。未设置时是 `http://127.0.0.1:3030/api`。
- `DATAMEDIA_DEFAULT_API_BASE`：Rust 编译时写入的默认接口根地址。设置项为空时用它；再没有才回落到 `http://127.0.0.1:3030/api`。

两个变量都要写成带 `/api` 的根，例如 `https://www.geodatamedia.com/api`。客户端自己拼接 `/drama`、`/auth`。

> 运行态下亦可参考 [docs/SOURCE_PROTOCOL.md](docs/SOURCE_PROTOCOL.md) 自行部署兼容协议的网关服务。

### 5. 启动、校验与打包

```bash
# 1. 启动 Tauri 桌面开发模式（热重载前端 + Rust）
npm run desktop

# 2. Rust 编译检查与单元测试
cargo check --workspace
cargo test --workspace

# 3. 前端类型检查与静态资源构建
npm run build

# 4. 打包桌面安装包（按需选择目标平台）
npm run build:mac
npm run build:mac:arm64
npm run build:mac:x64
npm run build:win
```

> 发布签名更新或打包示例配置可参考 [src-tauri/tauri.release.example.conf.json](src-tauri/tauri.release.example.conf.json)。

`npm run build:mac` 和 `npm run build:win` 会读 `src-tauri/.updater/private.key` 与 `password.txt`（已忽略，不在仓库里）。没有这两个文件时命令会直接退出。仓库里没有 `build:linux` 脚本。

GitHub Actions（`.github/workflows/release.yml`）在推送 `v*` 标签时自动打包 macOS arm64、macOS x64、Windows（NSIS）和 Linux（DEB）四平台安装包及签名更新包，并自动生成 `latest.json` 与 `SHA256SUMS.txt` 发布到 GitHub Release（客户端将通过 `src-tauri/tauri.updater.conf.json` 配置的 `latest.json` 自动检查更新并弹窗提示原地升级）。正式发布需在仓库 Secrets 中配置 `TAURI_SIGNING_PRIVATE_KEY` 与 `TAURI_SIGNING_PRIVATE_KEY_PASSWORD`；接口地址默认使用 `https://www.geodatamedia.com/api`，可在仓库 Variables 中通过 `DATAMEDIA_API_BASE` 覆盖。

---

## 合规与免责声明

- 本项目为通用桌面媒体下载、任务管理与本地封装工具。软件本身不包含任何版权内容、第三方站点采集规则或解锁逻辑，所有片源展示均由外部配置的数据接口提供。
- 涉及媒体流本地解密的功能模块，仅在调用方主动提供明确访问凭证与合法媒体资源的前提下作为技术能力运行。
- 请使用者严格遵守所在国家/地区的法律法规及相关服务条款，仅将本工具用于您拥有合法授权或已获版权许可的个人学习、技术研究及授权内容归档用途；任何因违规使用或分发受版权保护内容所产生的法律责任均由使用者自行承担。
