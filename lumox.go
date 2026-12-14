// Package lumoxtools — LumoxTools 混合型应用服务端 SDK（Go）。
//
// 第三方「服务端」用 app_secret 反向签名调用平台 /open/* 接口：
//   - sso/exchange  一次性 ticket 换 identity + balance + refresh_ticket
//   - sso/refresh   refresh_ticket 换新 identity + 新 refresh_ticket（滑动续期）
//   - deduct        积分扣除（identity + credits + ref_id + remark，ref_id 幂等）
//
// 反向签名：payload = nonce.requestId.timestamp.path.sha256(body)
//
//	signature = HMAC-SHA256(app_secret, payload)
package lumoxtools

import (
	"bytes"
	"crypto/hmac"
	"crypto/rand"
	"crypto/sha256"
	"encoding/hex"
	"encoding/json"
	"fmt"
	"io"
	"net/http"
	"strconv"
	"time"
)

// Error 平台业务错误（含 code，便于按错误码分支处理）
type Error struct {
	Code int
	Msg  string
}

// Error 实现 error 接口
func (e *Error) Error() string {
	return fmt.Sprintf("lumox: code=%d msg=%s", e.Code, e.Msg)
}

// Client 服务端客户端
type Client struct {
	App       string
	AppSecret string
	APIBase   string
	HTTP      *http.Client
}

// DefaultTimeout 默认超时 120s
var DefaultTimeout = 120 * time.Second

// New 创建客户端（apiBase 留空默认 https://api.lumoxtools.com）
func New(app, appSecret, apiBase string, timeout ...time.Duration) *Client {
	if apiBase == "" {
		apiBase = "https://api.lumoxtools.com"
	}

	httpTimeout := DefaultTimeout
	if len(timeout) > 0 && timeout[0] > 0 {
		httpTimeout = timeout[0]
	}

	return &Client{
		App:       app,
		AppSecret: appSecret,
		APIBase:   apiBase,
		HTTP:      &http.Client{Timeout: httpTimeout},
	}
}

// randHex 生成 n 字节随机 hex（crypto/rand）
func randHex(n int) string {
	b := make([]byte, n)
	if _, err := rand.Read(b); err != nil {
		return ""
	}

	return hex.EncodeToString(b)
}

// SignOpenRequest 反向签名：为调用平台 /open/* 接口生成 X-Lumox-* 签名头。
// path 为完整请求路径原文（如 /api/v1/open/deduct），body 为请求体原文。
func (c *Client) SignOpenRequest(path string, body []byte) map[string]string {
	ts := strconv.FormatInt(time.Now().Unix(), 10)
	nonce := randHex(8) // 16 位随机串
	rid := "lumox_" + randHex(16)
	sum := sha256.Sum256(body)
	payload := fmt.Sprintf(
		"%s.%s.%s.%s.%s",
		nonce, rid, ts, path, hex.EncodeToString(sum[:]),
	)
	mac := hmac.New(sha256.New, []byte(c.AppSecret))
	mac.Write([]byte(payload))

	return map[string]string{
		"X-Lumox-App":        c.App,
		"X-Lumox-Nonce":      nonce,
		"X-Lumox-Request-Id": rid,
		"X-Lumox-Timestamp":  ts,
		"X-Lumox-Signature":  hex.EncodeToString(mac.Sum(nil)),
	}
}

type envelopeResult struct {
	Code int             `json:"code"`
	Msg  string          `json:"msg"`
	Data json.RawMessage `json:"data"`
}

// callOpen 通用调用：POST {APIBase}/api/v1/open/{path}，解析业务 data
func (c *Client) callOpen(path string, reqBody any, out any) error {
	body, err := json.Marshal(reqBody)
	if err != nil {
		return err
	}
	req, err := http.NewRequest(http.MethodPost, c.APIBase+"/api/v1/open"+path, bytes.NewReader(body))
	if err != nil {
		return err
	}

	req.Header.Set("Content-Type", "application/json")
	for k, v := range c.SignOpenRequest(path, body) {
		req.Header.Set(k, v)
	}
	resp, err := c.HTTP.Do(req)
	if err != nil {
		return err
	}
	defer resp.Body.Close()

	data, err := io.ReadAll(io.LimitReader(resp.Body, 1<<20))
	if err != nil {
		return err
	}

	var envelope envelopeResult
	if err := json.Unmarshal(data, &envelope); err != nil {
		return fmt.Errorf("lumox: invalid json response,err:%s", err.Error())
	}
	if envelope.Code != 200 {
		return &Error{Code: envelope.Code, Msg: envelope.Msg}
	}
	if out != nil && len(envelope.Data) > 0 && string(envelope.Data) != "null" {
		return json.Unmarshal(envelope.Data, out)
	}

	return nil
}

// ExchangeResult sso/exchange 与 sso/refresh 的响应
type ExchangeResult struct {
	Identity      string `json:"identity"`       // 用户唯一标识（5 分钟有效）
	Balance       int64  `json:"balance"`        // 用户积分余额
	RefreshTicket string `json:"refresh_ticket"` // 续期票据（10 分钟有效）
}

// Exchange 换票：ticket → identity + balance + refresh_ticket
func (c *Client) Exchange(ticket string) (*ExchangeResult, error) {
	out := &ExchangeResult{}
	err := c.callOpen("/sso/exchange", map[string]string{"ticket": ticket}, out)
	if err != nil {
		return nil, err
	}

	return out, nil
}

// Refresh 续期：refresh_ticket → 新的一对（滑动续期）
func (c *Client) Refresh(refreshTicket string) (*ExchangeResult, error) {
	out := &ExchangeResult{}
	err := c.callOpen("/sso/refresh", map[string]string{
		"refresh_ticket": refreshTicket,
	}, out)
	if err != nil {
		return nil, err
	}

	return out, nil
}

// DeductResult 积分扣除结果
type DeductResult struct {
	Balance    int64 `json:"balance"`
	Duplicated bool  `json:"duplicated"` // ref_id 命中幂等，未重复扣费
}

// Deduct 扣积分：identity + credits + ref_id + remark → balance（ref_id 幂等）
func (c *Client) Deduct(identity string, credits int64,
	refID, remark string) (*DeductResult, error) {
	out := &DeductResult{}
	err := c.callOpen("/deduct", map[string]any{
		"identity": identity,
		"credits":  credits,
		"ref_id":   refID,
		"remark":   remark,
	}, out)
	if err != nil {
		return nil, err
	}

	return out, nil
}
