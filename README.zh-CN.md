# Libris

> 自托管、本地优先的电子书阅读器：Rust 服务端加 Web 客户端。

## 目录

- [背景](#背景)
- [安装](#安装)
- [使用](#使用)
- [开发](#开发)
- [贡献](#贡献)
- [许可证](#许可证)

## 背景

Libris 是个人使用的电子书书库与阅读器。数据由服务端掌握：书籍、元数据、阅读进度与标注都保存在自己机器上的 SQLite 数据库与书籍目录里。Web 客户端在浏览器中渲染 EPUB，已缓存的书可离线阅读。

界面参照 Apple 图书，阅读引擎是 [foliate-js](https://github.com/johnfactotum/foliate-js)。

目前完成的是工程骨架：服务端提供健康检查、客户端配置与（暂时为空的）书库列表接口，数据来自已迁移的 SQLite；Web 客户端有书库、笔记与设置三个页面。

后续按顺序实现：EPUB 导入、阅读器、标注、检索、离线读写，最后是可选的 AI 辅助与笔记导出。

架构说明、设计方案与调研资料放在 `docs/decisions/`，该目录不进仓库。

## 安装

需要较新的 Rust 工具链（版本见 `Cargo.toml` 的 `rust-version`），以及 Node.js 22 或更新版本和 pnpm。

```sh
git clone git@github.com:skyline93/Libris.git
cd Libris
pnpm --dir web install
```

## 使用

先构建 Web 客户端，再启动服务端：

```sh
pnpm --dir web build
cargo run --release
```

服务端监听 `127.0.0.1:8080`，在 `/` 提供构建好的客户端。数据默认写入 `./data`，可用 `LIBRIS_DATA_DIR` 修改。

| 环境变量 | 默认值 | 用途 |
| --- | --- | --- |
| `LIBRIS_DATA_DIR` | `./data` | 数据库、书籍与封面的存放目录 |
| `LIBRIS_BIND` | `127.0.0.1:8080` | 服务端监听地址 |
| `LIBRIS_WEB_DIR` | `./web/dist` | 构建后的 Web 客户端目录 |
| `RUST_LOG` | `info` | 日志过滤级别 |

前端开发时运行 `pnpm --dir web dev`，Vite 会把 `/api` 代理到 8080 端口的服务端。

## 开发

```sh
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace

pnpm --dir web lint
pnpm --dir web typecheck
pnpm --dir web test
```

持续集成会跑同样的检查，另外在拉取请求的提交上运行 [commitlint](https://commitlint.js.org/)，并用 [cargo-deny](https://embarkstudios.github.io/cargo-deny/) 检查依赖许可。

## 贡献

遵循 GitHub Flow：从 `main` 拉分支，开拉取请求，所有检查通过后再合并。提交信息遵循 [Conventional Commits](https://www.conventionalcommits.org/)，版本号遵循 [Semantic Versioning](https://semver.org/)。注释、文档与提交信息用英文。Agent 规则在 `.agents/rules/`。

## 许可证

[MIT](LICENSE) © Libris contributors
