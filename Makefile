# sdk/Makefile — 发布 LumoxTools 服务端 SDK（Node.js / Rust）
#
# 用法：
#   make check          发布前校验（node 语法 / cargo check）
#   make publish-node   发布 Node.js SDK 到 npm（需先 npm login）
#   make publish-rust   发布 Rust SDK 到 crates.io（需先 cargo login）
#   make publish        全部执行（nodejs + rust）
#
# Go 版 SDK 已托管到 GitHub 仓库：https://github.com/go-god/lumoxtools（go get 引入），
# 不在本地维护，故本 Makefile 不再含 go 相关 target。

.PHONY: all check publish publish-node publish-rust

all: publish

## 发布前校验
check:
	@echo "==> check nodejs"
	node --check nodejs/lumoxtools/index.js
	@echo "==> check rust"
	cd rust/lumoxtools && cargo check

## 发布全部
publish: publish-node publish-rust

## Node.js：发布到 npm
publish-node:
	@echo "==> publish nodejs SDK to npm"
	cd nodejs/lumoxtools && npm publish --registry=https://registry.npmjs.org/

## Rust：发布到 crates.io
publish-rust:
	@echo "==> publish rust SDK to crates.io"
	cd rust/lumoxtools && cargo publish --registry crates-io
