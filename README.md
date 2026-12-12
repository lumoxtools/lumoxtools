# lumoxtools（Go 服务端 SDK）

LumoxTools 混合型应用（页面 + API）的 **Go 服务端 SDK**：第三方「服务端」用 `app_secret` 反向签名调用平台开放接口，完成 SSO 换票、令牌续期、积分扣除。

> ⚠️ `app_secret` 是服务端签名密钥，只能放在你的后端（环境变量 / 密钥管理），绝不能下发到浏览器。

## 安装

```bash
go get github.com/lumoxtools/lumoxtools
```

## 快速开始

```go
package main

import (
    "log"
    "os"

    lumox "github.com/lumoxtools/lumoxtools"
)

func main() {
    c := lumox.New("my-app", os.Getenv("LUMOX_APP_SECRET"), "https://www.lumoxtools.com")

    // 1) SSO 换票
    r, err := c.Exchange(ticket)
    if err != nil { log.Fatal(err) }
    // r.Identity / r.Balance / r.RefreshTicket

    // 2) 积分扣除（ref_id 幂等）
    d, err := c.Deduct(r.Identity, 2, "task_9f3a2c71e0", "查看详情")
    if err != nil { log.Fatal(err) }
    // d.Balance

    // 3) 令牌续期（identity 过期 40078 时）
    n, err := c.Refresh(r.RefreshTicket)
    if err != nil { log.Fatal(err) }
    _ = n
}
```

## API

- `New(app, appSecret, apiBase string) *Client` — 创建客户端（`apiBase` 留空默认 `https://www.lumoxtools.com`）；
- `(*Client).Exchange(ticket string) (*ExchangeResult, error)` — 换票；
- `(*Client).Refresh(refreshTicket string) (*ExchangeResult, error)` — 续期；
- `(*Client).Deduct(identity string, credits int64, refID, remark string) (*DeductResult, error)` — 扣积分；
- `(*Client).SignOpenRequest(path string, body []byte) map[string]string` — 底层反向签名。

## 错误处理

接口返回非 200 时，返回 `*lumox.Error`（实现 `error`，带 `Code` 字段），可按错误码分支：

| code    | 含义                                                    |
| ------- | ------------------------------------------------------- |
| `40020` | 用户积分不足（充值后可用原 ref_id 重试）                |
| `40076` | SSO 票据无效 / 已使用 / 已过期                          |
| `40077` | 反向签名验签失败（检查 app_secret、时间戳、nonce）      |
| `40078` | identity 已过期（用 refresh_ticket 调 Refresh 续期）    |
| `40079` | refresh_ticket 无效 / 已过期（需用户重新从 Lumox 进入） |

## 反向签名

```
bodySum   = sha256_hex(请求体原文)
payload   = nonce + "." + requestId + "." + timestamp + "." + path + "." + bodySum
signature = hmac_sha256_hex(app_secret, payload)
```

请求头：`X-Lumox-App`、`X-Lumox-Nonce`（16 位随机）、`X-Lumox-Request-Id`、`X-Lumox-Timestamp`、`X-Lumox-Signature`。

## License

MIT