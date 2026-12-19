# DataMedia Source Protocol

`datamedia-desktop` 客户端不包含任何站点的私有爬虫、签名算法或密钥。所有在线片源浏览、搜索、解析与账号权益均通过配置中的 `apiBase` 请求 DataMedia 标准 HTTP/JSON 接口。

客户端把下文路径直接拼在 `apiBase` 后，不会再加一层 `/api`。官方打包的默认值是 `https://www.geodatamedia.com/api`，因此 `GET /drama/sources` 的完整地址是 `https://www.geodatamedia.com/api/drama/sources`。未设置时回落到 `http://127.0.0.1:3030/api`。需要登录的请求带 `Authorization: Bearer <token>`；有设备号时另带 `x-device-id`。

所有响应均使用统一包络格式：

```json
{
  "code": 200,
  "message": "Success",
  "success": true,
  "data": {}
}
```

当返回 HTTP `401` 时，客户端会清空本地过期凭证并提示重新登录。

---

## 1. 片源读取与识别接口（公开可用；已登录时附带 `Authorization: Bearer <token>`）

### 1.1 获取数据源列表（公开）
- `GET /drama/sources`
- 响应 `data`: `PlatformInfo[]`

### 1.2 热门搜索词（公开）
- `GET /drama/hot-keywords`
- 响应 `data`: `string[]`

### 1.3 浏览片源目录 / 榜单（公开）
- `GET /drama/sources/{platform}/catalog?category={slug}&genre={slug}&page={n}&cache={1|0}`
- 响应 `data`: `CatalogPage`（含 `results` 与可选 `genres`、`totalPages`、`hasMore`）

### 1.4 关键词检索（公开）
- `GET /drama/sources/{platform}/search?keyword={kw}&page={n}`
- 响应 `data`: `SearchPageResult`

### 1.5 作品与分集目录（公开）
- `GET /drama/sources/{platform}/works/{id}`
- 响应 `data`: `WorkDetail`（含 `episodes: [{ id, index, title, locked }]`）

### 1.6 分享文本 / 链接识别（公开）
- `POST /drama/sources/parse-url`
- 请求体：`{ "url": "<用户输入文本或链接>" }`
- 响应 `data`：`{ "platform": "<source-id>", "id": "<work-id>" }`

---

## 2. 鉴权接口（需 `Authorization: Bearer <token>`）

### 2.1 解析单集媒体直链
- `POST /drama/sources/{platform}/works/{id}/episodes/{episodeId}/resolve`
- 响应 `data`: `MediaPlan`（默认直连 `url`、同一清晰度的备用直连 `backupUrl`、服务端签名的代理下载地址 `proxyUrl`、可选多清晰度 `variants`、自定义请求头 `headers`，以及可选的 16 字节 hex 编码 AES-CTR 内容密钥 `contentKey`）。`variants[]` 同样带 `url`、`backupUrl` 与 `proxyUrl`。
- 桌面端下载优先使用直连地址 `url + headers`，失败后自动按顺序回退到 `backupUrl + headers` 和服务端签名的 `proxyUrl`。

### 2.2 批量解析多集媒体直链
- `POST /drama/sources/{platform}/works/{id}/resolve-batch`
- 请求体：`{ "episode_ids": ["ep1", "ep2"] }`
- 响应 `data`:
```json
{
  "items": [
    { "episode_id": "ep1", "ok": true, "plan": { "url": "...", "headers": [], "contentKey": null } },
    { "episode_id": "ep2", "ok": false, "error": "权限不足或解析失败" }
  ]
}
```

### 2.3 获取当前账号权益与能力声明
- `GET /membership/capabilities`
- 响应 `data`:
```json
{
  "is_vip": true,
  "plan_code": "month",
  "level": 3,
  "expires_at": "2027-01-01T00:00:00Z",
  "max_batch_select": 50,
  "free_daily_resolves": 3,
  "features": [
    "source.browse",
    "source.resolve.free",
    "source.resolve",
    "batch.select",
    "relay.download"
  ]
}
```

### 2.4 当前用户信息
- `GET /auth/me`
- 响应 `data`: `{ "user": { "id": 1, "username": "...", "phone": "...", "role": "user" } }`

### 2.5 云端媒体网关任务接口
- `POST /gateway/parse`：提交媒体链接解析任务，`{ "url": "<link>" }` -> `{ "task_id": "...", "status": "pending" }`
- `POST /gateway/transcribe`：提交音视频转文本任务，`{ "url": "...", "source": "link" | "upload", "benefit_code": "video_to_text_link" | "audio_to_text", "duration_sec": 120, "file_mb": 12.5 }` -> `{ "task_id": "...", "status": "pending" }`
- `POST /gateway/upload-url`：申请预签名上传地址，`{ "key": "...", "content_type": "audio/mpeg" }` -> `{ "url": "...", "public_url": "...", "key": "..." }`
- `GET /gateway/tasks/{taskId}`：查询异步任务进度与结果（`status`: `pending` / `processing` / `completed` / `failed`）

---

## 3. 登录与公开配置接口

- `GET /config/public`：返回
  `{ "recaptcha": { "siteKey": "..." }, "captcha": { "region": "cn", "prefix": "...", "sceneId": "..." }, "google": { "clientId": "..." } }`。
  未启用的字段为空。桌面端优先用阿里云验证码 2.0（`captcha.prefix` 与 `captcha.sceneId` 都非空），否则回落到 reCAPTCHA。
- `POST /sms/send-code`：`{ "phone": "<phone>", "captcha_verify_param": "<aliyun>" }` 或 `{ "phone": "<phone>", "recaptcha_token": "<token>" }`。
  响应 `data`：`{ "message": "...", "captchaResult": true, "bizResult": true }`。`captchaResult` 为 `false` 时客户端弹出二次滑块，不发短信。
- `POST /email/send-code`：`{ "email": "<email>", "captcha_verify_param": "<aliyun>" }` 或 `{ "email": "<email>", "recaptcha_token": "<token>" }`，响应结构与短信验证码一致。
- `POST /auth/login`：请求头带 `x-device-id`。
  - 短信登录：`{ "loginType": "sms", "phone": "<phone>", "code": "<验证码>", "channel": "DESKTOP" }`
  - 邮箱登录：`{ "loginType": "email", "email": "<email>", "code": "<验证码>", "channel": "DESKTOP" }`
  - 密码登录：`{ "loginType": "password", "username": "<phone|email|username>", "password": "<pwd>", "channel": "DESKTOP" }`
  - 响应 `data`：`{ "token": "<jwt>", "user": { ... } }`
- `POST /auth/logout`：退出登录
- `POST /log/action`：可选的桌面端行为日志。失败被客户端忽略，不影响片源功能。
