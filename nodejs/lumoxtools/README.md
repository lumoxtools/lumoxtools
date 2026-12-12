# lumoxtools（Node.js 服务端 SDK）

LumoxTools 混合型应用（页面 + API）的 **Node.js 服务端 SDK**：第三方「服务端」用 `app_secret` 反向签名调用平台开放接口，完成 SSO 换票、令牌续期、积分扣除。

> ⚠️ `app_secret` 是服务端签名密钥，**只能放在你的后端**（环境变量 / 密钥管理），绝不能下发到浏览器或客户端。

## 安装

```bash
npm install lumoxtools

# npm install -g lumoxtools
```

要求 Node.js >= 18（内置 `fetch`）。

## 快速开始

```js
const { init } = require("lumoxtools");

const lumox = init({
  app: "my-app",                                // 应用编码（开发者中心提交应用时的 code）
  appSecret: process.env.LUMOX_APP_SECRET,      // 签名密钥（开发者中心获取）
  apiBase: "https://www.lumoxtools.com",        // 可选，默认 https://www.lumoxtools.com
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
| `apiBase` | string | 否 | 平台地址，默认 `https://www.lumoxtools.com` |

返回一个客户端实例：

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

## License

MIT
