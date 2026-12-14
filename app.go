// app.go 统一网关客户端（用户侧）：用 Access Token 调用上架应用（自研 + 第三方纯 API）。
//
// 调用模式：
//
//	{METHOD} /api/v1/apps/{code}/{sub_path}?{query}
//	x-lumoxtools-apikey: <access_token>
//	X-Content-Type: application/json   # POST 时声明请求体格式（可选）
package lumoxtools

import (
	"bytes"
	"fmt"
	"io"
	"net/http"
	"strconv"
	"strings"
	"time"
)

// AppClient 统一网关客户端
type AppClient struct {
	APIKey  string
	APIBase string
	HTTP    *http.Client
}

const defaultBaseURL = "https://api.lumoxtools.com"

// NewAppClient 创建网关客户端。
// apiKey 为用户 Access Token（lmx_ 前缀）；apiBase 留空默认 https://api.lumoxtools.com。
func NewAppClient(apiKey, apiBase string) *AppClient {
	if apiBase == "" {
		apiBase = defaultBaseURL
	}

	return &AppClient{
		APIKey:  apiKey,
		APIBase: strings.TrimRight(apiBase, "/"),
		HTTP:    &http.Client{Timeout: 120 * time.Second},
	}
}

// AppResult 网关调用结果：应用响应原文 + 积分信息头。
type AppResult struct {
	Status      int    // 应用响应状态码
	ContentType string // 应用响应 Content-Type
	Body        []byte // 应用响应原文
	Cost        int64  // 本次消耗积分（X-Lumox-Cost）
	Balance     int64  // 消耗后余额（X-Lumox-Balance）
	RequestID   string // 本次调用唯一 ID（X-Lumox-Request-Id，对账/幂等）
}

// Call 调用上架应用：method/subPath/query/body 全透传给应用服务。
// subPath 以 / 开头（如 /get_available_quality/abc123）；POST 时可传 contentType 声明请求体格式。
func (c *AppClient) Call(code, method, subPath, rawQuery string, body []byte, contentType string) (*AppResult, error) {
	if code == "" {
		return nil, fmt.Errorf("lumox: app code is required")
	}

	if !strings.HasPrefix(subPath, "/") {
		subPath = "/" + subPath
	}
	url := fmt.Sprintf("%s/api/v1/apps/%s%s", c.APIBase, code, subPath)
	if rawQuery != "" {
		url += "?" + rawQuery
	}
	req, err := http.NewRequest(strings.ToUpper(method), url, bytes.NewReader(body))
	if err != nil {
		return nil, err
	}

	req.Header.Set("x-lumoxtools-apikey", c.APIKey)
	if contentType != "" {
		req.Header.Set("X-Content-Type", contentType)
	}
	resp, err := c.HTTP.Do(req)
	if err != nil {
		return nil, err
	}
	defer resp.Body.Close()

	data, err := io.ReadAll(io.LimitReader(resp.Body, 10<<20))
	if err != nil {
		return nil, err
	}

	return &AppResult{
		Status:      resp.StatusCode,
		ContentType: resp.Header.Get("Content-Type"),
		Body:        data,
		Cost:        headerInt(resp, "X-Lumox-Cost"),
		Balance:     headerInt(resp, "X-Lumox-Balance"),
		RequestID:   resp.Header.Get("X-Lumox-Request-Id"),
	}, nil
}

// Get GET 调用（无请求体）。
func (c *AppClient) Get(code, subPath, rawQuery string) (*AppResult, error) {
	return c.Call(code, http.MethodGet, subPath, rawQuery, nil, "")
}

// Post POST 调用（body 为请求体原文，contentType 声明请求体格式）。
func (c *AppClient) Post(code, subPath, rawQuery string, body []byte, contentType string) (*AppResult, error) {
	return c.Call(code, http.MethodPost, subPath, rawQuery, body, contentType)
}

// Put PUT 调用（body 为请求体原文，contentType 声明请求体格式）。
func (c *AppClient) Put(code, subPath, rawQuery string, body []byte, contentType string) (*AppResult, error) {
	return c.Call(code, http.MethodPut, subPath, rawQuery, body, contentType)
}

// Patch PATCH 调用（body 为请求体原文，contentType 声明请求体格式）。
func (c *AppClient) Patch(code, subPath, rawQuery string, body []byte, contentType string) (*AppResult, error) {
	return c.Call(code, http.MethodPatch, subPath, rawQuery, body, contentType)
}

// Delete DELETE 调用（body 为请求体原文，contentType 声明请求体格式，无请求体时传 nil/""）。
func (c *AppClient) Delete(code, subPath, rawQuery string, body []byte, contentType string) (*AppResult, error) {
	return c.Call(code, http.MethodDelete, subPath, rawQuery, body, contentType)
}

// headerInt 读取响应头整数（缺失/非法返回 0）。
func headerInt(resp *http.Response, key string) int64 {
	n, _ := strconv.ParseInt(resp.Header.Get(key), 10, 64)
	return n
}
