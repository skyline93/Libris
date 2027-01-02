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

界面参照 Apple 图书。

目前可用的功能：把 EPUB 导入服务端书库（流式上传、按 SHA-256 去重、抽取元数据、封面与目录），在阅读器中分页阅读（目录、外观设置、阅读进度保存），标注——书签、五色高亮与笔记，可导出为 Markdown 或 JSON，跨书全文检索并跳到对应章节，书库排序、状态筛选与集合，带每日阅读目标的"阅读中"页，书籍详情页，以及离线读写：应用外壳与打开过的书会被缓存，可把书固定为离线可用，离线期间的进度、标注、阅读时长、书状态与设置会进入队列并在恢复联网后重放。

后续实现：可选的 AI 辅助与笔记库导出。

架构说明、设计方案与调研资料放在 `docs/decisions/`，该目录不进仓库。

## 安装

需要较新的 Rust 工具链（版本见 `Cargo.toml` 的 `rust-version`），以及 Node.js 22 或更新版本和 pnpm。

```sh
git clone --recurse-submodules git@github.com:skyline93/Libris.git
cd Libris
pnpm --dir web install
```

阅读引擎 [foliate-js](https://github.com/johnfactotum/foliate-js) 以 git 子模块形式固定在 `vendor/foliate-js`。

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
| `LIBRIS_CANONICAL_ORIGIN` | 未设置 | 浏览器必须使用的 origin；其他域名的页面导航会跳转到它 |
| `LIBRIS_FEATURES_AI` | 关闭 | 暴露助手接口；还需要设置下面的端点 |
| `LIBRIS_LLM_BASE_URL` | 未设置 | OpenAI 兼容端点，例如 `http://127.0.0.1:11434/v1`；未设置则 AI 关闭 |
| `LIBRIS_LLM_MODEL` | 设置端点时必填 | 默认模型名 |
| `LIBRIS_LLM_MODEL_FAST` / `_MID` / `_STRONG` | 默认模型 | 按角色覆盖 |
| `LIBRIS_LLM_API_KEY` | 未设置 | 端点 Bearer 密钥 |
| `LIBRIS_EMBED_BASE_URL` | LLM 端点 | 嵌入端点 |
| `LIBRIS_EMBED_MODEL` | `bge-m3` | 嵌入模型 |
| `LIBRIS_EMBED_API_KEY` | 未设置 | 嵌入端点 Bearer 密钥 |
| `RUST_LOG` | `info` | 日志过滤级别 |

前端开发时运行 `pnpm --dir web dev`，Vite 会把 `/api` 代理到 8080 端口的服务端。

启用助手后，可以让它先读完一本书再回答。在终端对运行中的服务端构建知识层：

```sh
libris process --book <book-id> --estimate          # 预计调用数与 token
libris process --book <book-id> --base-url http://127.0.0.1:8080 --token <token>
libris process --book <book-id> --base-url http://127.0.0.1:8080 --token <token> --force
libris storymap --book <book-id> --base-url http://127.0.0.1:8080 --token <token>
```

`libris storymap` 为活动版本生成章节地图与人物档案；助手只把其中的段落当上下文，不当证据。

构建写入 `data/kb/<book>/<version>/`，快照完整后才会切换活动版本；在此之前旧版本继续服务。令牌需要 `ai` 权限。

## 部署

仓库包含多阶段 `Dockerfile` 和带 Caddy（自动 HTTPS 与 HTTP/2）的 `docker-compose.yml`：

```sh
LIBRIS_DOMAIN=books.example.com docker compose up -d --build
```

离线功能需要 HTTPS 或 `localhost`，浏览器才能注册 Service Worker。Docker 部署、反向代理、配置项与离线行为见 [docs/deploy.md](docs/deploy.md)，备份与恢复见 [docs/backup.md](docs/backup.md)。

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

### 知识层引擎

`libris process` 为一本书构建的知识层（实体、关系、向量与故事地图）按快照版本存储。默认存成 JSON 文件并在内存里检索，只需要 Rust 工具链。两个可选的 Cargo feature 改为用嵌入式数据库存储；两个引擎与默认实现通过同一套契约测试。

| Feature | 引擎 | 给构建增加 |
| --- | --- | --- |
| `backend-lbug` | 图存 [Ladybug](https://github.com/LadybugDB/ladybug)（`lbug`） | C++ 工具链与 OpenSSL 3 |
| `backend-lance` | 向量存 [LanceDB](https://lancedb.com/)（`lancedb`） | 庞大的 Rust 依赖树：冷构建需要数分钟与数 GB 产物 |

```sh
cargo build --release --features backend-lbug,backend-lance
```

`backend-lance` 是依赖树唯一越出“仅宽松许可”规则的地方：`lancedb` 经 `lance-index -> dirs -> dirs-sys` 引入 `option-ext`（MPL-2.0）。`deny.toml` 把它记为唯一的例外。

快照由写入它的引擎读回。未开启某个 feature 的服务端仍能读取默认引擎写的快照；对它打不开的快照，知识层为空，用 `libris process --book <book-id> --base-url <url> --token <token>` 重建即可。

`lbug` 链接的是它的 build script 从项目 GitHub release 下载的预编译 Ladybug 库。把 `LBUG_VERSION` 设为 `server/Cargo.toml` 里 crate 的版本，库才与 crate 编写时对应的头文件一致；CI 已这样做。若要改为从 crate 自带的源码编译该库，设置 `LBUG_BUILD_FROM_SOURCE=1`；在用 Homebrew 的 macOS 上，还需要让 `OPENSSL_ROOT_DIR` 与 `CMAKE_PREFIX_PATH` 指向 `openssl@3`。

## 贡献

遵循 GitHub Flow：从 `main` 拉分支，开拉取请求，所有检查通过后再合并。提交信息遵循 [Conventional Commits](https://www.conventionalcommits.org/)，版本号遵循 [Semantic Versioning](https://semver.org/)。注释、文档与提交信息用英文。Agent 规则在 `.agents/rules/`。

## 许可证

[MIT](LICENSE) © Libris contributors
