<div align="center">

<img src="public/logo.svg" alt="DataMedia Desktop Logo" width="88" height="88" />

# DataMedia Desktop

**开源跨平台音视频工作台：短剧免费批量下载 · 抖音直播自动录制 · 本地 Whisper 离线语音转文本**

基于 **Tauri v2 + React 19 + Rust** 打造的轻量级原生桌面客户端，全面支持 **macOS (Apple Silicon / Intel) · Windows · Linux**。集 **红果短剧 / TikTok 短剧 / 河马 / 西饭批量下载与无损合并**、**抖音直播开播自动值守录制与弹幕监控**、**本地 `whisper.cpp` 免费离线转文字（一键安装）与官方云端转写** 于一体。

[![Release](https://img.shields.io/github/v/release/geodatamedia/datamedia-desktop?label=Release&color=6366F1)](https://github.com/geodatamedia/datamedia-desktop/releases/latest)
[![Platform](https://img.shields.io/badge/Platform-macOS%20%7C%20Windows%20%7C%20Linux-5934C5)](#快速下载)
[![Tauri v2](https://img.shields.io/badge/Tauri-v2-24C8DB?logo=tauri&logoColor=white)](https://v2.tauri.app/)
[![Rust](https://img.shields.io/badge/Rust-Native-CE422B?logo=rust&logoColor=white)](https://www.rust-lang.org/)
[![Whisper.cpp](https://img.shields.io/badge/Whisper.cpp-Offline%20ASR-2C9D77)](#2-语音转文本本地-whisper-离线--官方云端双引擎)
[![License](https://img.shields.io/badge/License-AGPLv3%20%2F%20MIT-7C3AED)](LICENSE)

[官网在线版](https://www.geodatamedia.com) · [下载客户端](https://github.com/geodatamedia/datamedia-desktop/releases/latest) · [核心功能](#核心功能) · [产品预览](#产品预览) · [本地运行](#本地运行) · [开源协议](#开源协议与免责声明)

</div>

---

## 快速下载

前往 [GitHub Releases](https://github.com/geodatamedia/datamedia-desktop/releases/latest) 下载对应平台安装包，开箱即用，支持应用内自动检查更新：

| 平台 | 安装包 | 适用设备 |
| :--- | :--- | :--- |
| **macOS (Apple Silicon)** | `DataMedia_*_macos-arm64.dmg` | M1 / M2 / M3 / M4 芯片 Mac（支持 Metal GPU 加速） |
| **macOS (Intel)** | `DataMedia_*_macos-x64.dmg` | Intel 芯片 Mac |
| **Windows (x64)** | `DataMedia_*_windows-x64-setup.exe` | Windows 10 / 11 64 位 |
| **Linux (x64)** | `DataMedia_*_linux-x64.deb` | Ubuntu / Debian 64 位 |

> 桌面端与 [DataMedia 网页版](https://www.geodatamedia.com) 账号互通，支持浅色 / 深色双主题切换与系统 / HTTP / SOCKS5 代理配置。

---

## 核心功能

### 1. 抖音直播监控与自动录制（Douyin Live Recorder）
- **24 小时开播自动值守录制**：批量添加抖音直播间链接或房间号，主播开播自动启动录制，支持**原画 / 高清 / 标清 / 流畅**多画质选择与**仅录音频**模式。
- **防损坏分段封装**：支持 30 / 60 分钟自动分段与高容错流式录制，断网或异常中断也能保留已录内容，下播自动无损转为通用 MP4，并支持硬盘剩余空间保护。
- **实时弹幕 / 礼物监控与提醒**：支持绑定抖音账号追踪在线人数、实时弹幕、抖币礼物与关键词提醒，支持飞书 / 企业微信 / 钉钉群机器人 Webhook 开播与下播通知，支持一键导出 CSV 记录。
- **录制素材库 & 一键转文本**：按主播自动归档录播文件，支持多段录像无损合并，并支持**边播边转**（每分钟自动切片出字）与**下播自动转文本**。

### 2. 语音转文本：本地 Whisper 离线 + 官方云端双引擎
- **本地 Whisper 离线转录（免费无限时长）**：
  - 基于原生 **`whisper.cpp`**，**零 Python 依赖**，在「设置 → 转录引擎」内即可**一键安装引擎**并一键下载中文模型（Tiny / Small / Medium / Large-v3-Turbo，内置国内高速镜像 `hf-mirror`）。
  - 支持 macOS Apple Silicon **Metal GPU 加速**、Windows 原生二进制自动解压与 Linux 自动编译，音频与文稿数据完全不出本机。
- **DataMedia 官方云端转录（免配置高速识别）**：无需下载模型、不占本机算力，按分钟透明计费，支持个人中心查看实时积分余额与积分流水。
- **统一转文本工作台**：承接短剧剧集、直播录制与本地音视频（MP4 / MOV / MKV / MP3 / M4A / WAV 等），支持**时间轴悬浮预览、全屏文内关键词高亮搜索、带时间轴复制、批量合并导出 TXT 与 SRT 字幕文件**。

### 3. 短剧解析、免费批量下载与无损合并
- **多平台短剧支持**：支持 **红果短剧、TikTok 短剧（TikTok Short Drama）、河马剧场、西饭短剧** 的热播榜单浏览、剧名关键词搜索与分享链接 / 口令一键解析。
- **免费全集批量下载**：自研 Rust 多线程分片下载引擎（支持断点续传、超时重试、本地 AES-CTR 解密），支持多清晰度选集批量入队下载。
- **本地 FFmpeg 无损合并整剧 MP4**：内置跨平台 FFmpeg / FFprobe，本地零重编码极速拼接多集短剧为完整单文件 MP4，画质零损失。

---

## 产品预览

<table>
  <tr>
    <td align="center" width="50%">
      <img src="docs/screenshots/home.jpg" alt="DataMedia 短剧下载与直播录制工作台首页" width="100%" />
      <br />
      <strong>工作台首页</strong> — 浅色 / 深色双主题，原生轻量高响应
    </td>
    <td align="center" width="50%">
      <img src="docs/screenshots/feed.jpg" alt="红果短剧、TikTok短剧、河马、西饭热播榜单" width="100%" />
      <br />
      <strong>热播榜单</strong> — 实时榜单浏览、题材筛选与全集批量下载
    </td>
  </tr>
  <tr>
    <td align="center" width="50%">
      <img src="docs/screenshots/search.jpg" alt="短剧关键词片源搜索与批量下载" width="100%" />
      <br />
      <strong>片源搜索</strong> — 跨平台剧名关键词检索与快速选集下载
    </td>
    <td align="center" width="50%">
      <img src="docs/screenshots/link-parse.jpg" alt="红果短剧与TikTok短剧分享链接解析下载" width="100%" />
      <br />
      <strong>链接解析</strong> — 粘贴分享链接、口令或作品 ID 直达全集下载
    </td>
  </tr>
</table>

---

## 技术栈与项目结构

基于 **Tauri v2 + React 19 + TypeScript + Ant Design + Rust Workspace** 构建，冷启动快、内存占用低，任务队列与文稿数据通过本地 SQLite 持久化。

- `src/` — React 19 桌面界面（短剧助手、抖音直播监控、转文本中心、个人中心、系统设置）
- `src-tauri/` — Tauri v2 桌面壳层、本地 Whisper 引擎管理与离线推理、FFmpeg 音视频处理
- `crates/dm-download` — Rust 多线程分片下载与断点续传引擎
- `crates/dm-live` — 抖音直播间状态探测、弹幕推送、自动录制与切片引擎
- `crates/dm-db` / `crates/dm-net` / `crates/dm-core` — SQLite 持久化、网络代理与公共基础库

---

## 本地运行

前置环境：**Node.js >= 18**、**Rust (stable)** 及 [Tauri v2 系统依赖](https://v2.tauri.app/start/prerequisites/)。

```bash
# 1. 安装前端依赖
npm install

# 2. 按当前系统准备 FFmpeg / FFprobe（三选一）
npm run setup:mac     # macOS
npm run setup:win     # Windows
npm run setup:linux   # Linux

# 3. 启动桌面端开发模式
npm run desktop
```

常用校验命令：

```bash
cargo check --workspace   # Rust 编译检查
npm run build             # 前端类型检查与构建
```

---

## 开源协议与免责声明

- **开源协议**：底层 Rust 核心库（`crates/*`）采用 `MIT OR Apache-2.0` 许可；桌面应用壳层（`src/`、`src-tauri/`）采用 [`AGPL-3.0-only`](LICENSE) 许可。商业闭源分发请联系维护者获取授权。
- **合规声明**：本项目为通用本地音视频下载、直播录制与语音转文本工具，不包含任何版权内容或受限站点破解逻辑。请遵守所在国家/地区的法律法规及平台服务条款，仅将本工具用于个人学习、技术研究及已获合法授权的内容归档。

---

<sub>Keywords: DataMedia, 短剧下载, 红果短剧下载, TikTok 短剧下载, 河马短剧, 西饭短剧, 短剧批量下载, FFmpeg 无损合并, 抖音直播录制, 抖音直播监控, 开播自动录制, 直播弹幕监控, 直播转文字, 语音转文本, 本地 Whisper, whisper.cpp, 离线语音转文字, 视频转字幕 SRT, Tauri v2, Rust Desktop App</sub>
