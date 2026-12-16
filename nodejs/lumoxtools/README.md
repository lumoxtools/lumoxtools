# lumoxtools（Node.js SDK）

LumoxTools 的 **Node.js SDK**，分两套，用途与鉴权方式不同：

| SDK | 用途 | 鉴权方式 |
| --- | --- | --- |
| **服务端 SDK** | 混合型应用（第三方「服务端」） | `app_secret` 反向签名 |
| **统一网关 SDK** | 调用上架应用（用户侧） | Access Token（`x-lumoxtools-apikey`） |

## 安装

```bash
npm install lumoxtools
```

要求 Node.js >= 18（内置 `fetch`）。

---

# 一、服务端 SDK（混合型应用）

第三方「服务端」用 `app_secret` 反向签名调用平台 `/open/*` 接口，完成 SSO 换票、令牌续期、积分扣除。

> ⚠️ `app_secret` 是服务端签名密钥，**只能放在你的后端**（环境变量 / 密钥管理），绝不能下发到浏览器或客户端。

## 快速开始

```js
const { init } = require("lumoxtools");

const lumox = init({
  app: "my-app",                                // 应用编码（开发者中心提交应用时的 code）
  appSecret: process.env.LUMOX_APP_SECRET,      // 签名密钥（开发者中心获取）
  apiBase: "https://api.lumoxtools.com",        // 可选，默认 https://api.lumoxtools.com
});

// 1) SSO 换票：用户从 Lumox 跳入你的站点，SSO 回调收到 ticket
const r = await lumox.exchange(ticket);
// => { identity, balance, refresh_ticket }
//    identity 5 分钟有效，refresh_ticket 10 分钟有效

// 2) 积分扣除：你的接口需要向用户收费时
const d = await lumox.deduct(r.identity, 2, "task_9f3a2c71e0", "查看详情");
// => { balance }   扣 2 积分，ref_id 幂等（网络重试不重复扣费）

// 3) 令牌续期：identity 过期（40078）时，用 refresh_ticket 换新的一对
const n = await lumox.refresh(r.refresh_ticket);
// => { identity, balance, refresh_ticket }
```

## API

### `init(options)`

| 参数 | 类型 | 必填 | 说明 |
|---|---|---|---|
| `app` | string | 是 | 应用编码（tools.code） |
| `appSecret` | string | 是 | 签名密钥（仅服务端持有） |
| `apiBase` | string | 否 | 平台地址，默认 `https://api.lumoxtools.com` |

### `exchange(ticket)`

- `ticket`：用户点应用卡片后，Lumox 302 到你的 SSO 回调地址 `?ticket=...` 的值；
- 返回：`{ identity, balance, refresh_ticket }`；
- `identity` 是用户唯一标识（5 分钟有效），`refresh_ticket` 用于续期（10 分钟有效）。

### `refresh(refreshTicket)`

- 用未过期的 `refresh_ticket` 换新 `identity` + 新 `refresh_ticket`（滑动续期，服务端自闭环，无需用户回跳）；
- 返回：`{ identity, balance, refresh_ticket }`。

### `deduct(identity, credits, refId, remark)`

- `identity`：用户唯一标识（换票所得）；
- `credits`：本次扣除积分（正整数）；
- `refId`：幂等键，8-64 位字母/数字/`_`/`-`（业务唯一键，如任务 ID）；
- `remark`：扣费原因（记入积分流水，便于对账）；
- 返回：`{ balance }`（扣费后用户余额）。

### `signOpenRequest(path, body)`

- 暴露的底层反向签名函数，用于自定义扩展其它 `/open/*` 接口；
- `path` 为完整请求路径原文（如 `/api/v1/open/deduct`）。

## 反向签名

所有 `/open/*` 接口统一反向签名鉴权：

```
bodySum   = sha256_hex(请求体原文)
payload   = nonce + "." + requestId + "." + timestamp + "." + path + "." + bodySum
signature = hmac_sha256_hex(app_secret, payload)
```

请求头：`X-Lumox-App`、`X-Lumox-Nonce`（16 位随机）、`X-Lumox-Request-Id`、`X-Lumox-Timestamp`、`X-Lumox-Signature`。

## 错误处理

接口返回非 200 时，抛出带 `code` 字段的 Error，常见错误码：

| code | 含义 |
|---|---|
| `40020` | 用户积分不足（充值后可用原 ref_id 重试） |
| `40076` | SSO 票据无效 / 已使用 / 已过期 |
| `40077` | 反向签名验签失败（检查 app_secret、时间戳、nonce） |
| `40078` | identity 已过期（用 refresh_ticket 调 refresh 续期） |
| `40079` | refresh_ticket 无效 / 已过期（需用户重新从 Lumox 进入） |

---

# 二、统一网关 SDK（用户侧）

用 Access Token 调用上架应用（自研 + 第三方纯 API），统一走网关 `/api/v1/apps/{code}/{sub_path}`：

```http
{METHOD} /api/v1/apps/{code}/{sub_path}?{query}
x-lumoxtools-apikey: <access_token>
```

## 快速开始

```js
const { initApp } = require("lumoxtools");

const app = initApp({
  apiKey: "lmx_xxx",                       // Access Token（控制台生成）
  apiBase: "https://api.lumoxtools.com",   // 可选，默认 https://api.lumoxtools.com
});

// GET 调用
const r = await app.call("yt-downloader", "GET", "/get_available_quality/abc123", "x=1");
// => { status, contentType, body, cost, balance, requestId }

// POST 调用
const p = await app.post("some-app", "/tasks", "", JSON.stringify({ a: 1 }), "application/json");

// PUT / PATCH / DELETE 调用
const u = await app.put("some-app", "/tasks/1", "", JSON.stringify({ a: 2 }), "application/json");
const c = await app.patch("some-app", "/tasks/1", "", JSON.stringify({ done: true }), "application/json");
const d = await app.del("some-app", "/tasks/1");
```

## API

- `initApp({ apiKey, apiBase })`：创建网关客户端；
- `call(code, method, subPath, rawQuery, body, contentType)`：通用调用，method/subPath/query/body 全透传（支持任意 HTTP 方法）；
- 便捷方法：`get(code, subPath, rawQuery)`、`post / put / patch(code, subPath, rawQuery, body, contentType)`、`del(code, subPath, rawQuery, body, contentType)`（DELETE，因 `delete` 为保留字改用 `del`）；
- 返回：`status`（应用状态码）、`body`（应用响应原文）、`cost` / `balance` / `requestId`（积分信息头）。

## 示例：调用自研 YouTube 下载器

自研应用编码为 `youtube-downloader`，统一走 `/api/v1/apps/youtube-downloader/*`（解析/探测免费，首次成功下载扣 5 积分，缓存有效期内重复下载免费）：

```js
const { initApp } = require("lumoxtools");
const app = initApp({ apiKey: "lmx_xxx", apiBase: "https://api.lumoxtools.com" });

// 1) 解析视频信息（免费）：videos[] / audios[] 中 id、quality 均为 string，bitrate、size 为 number
const info = await app.get("youtube-downloader", "/video/info", "url=https%3A%2F%2Fwww.youtube.com%2Fwatch%3Fv%3DdQw4w9WgXcQ");

// 2) 创建下载：quality_id 取上一步 videos[].id（如 "137"）
const dl = await app.post(
  "youtube-downloader",
  "/download",
  "",
  JSON.stringify({ url: "https://www.youtube.com/watch?v=dQw4w9WgXcQ", type: "video", quality_id: "137" }),
  "application/json"
);
// 若返回的 audio_file 非空，表示音视频分轨，需同时下载 audio_file 并用 FFmpeg 合并
```

---

## License

MIT
