# Development Documentation / 开发文档

This directory contains development guides, design notes, and progress records for the Rust rewrite.
Keep setup and verification instructions with the work they describe.

本目录存放 Rust 重构的开发指南、设计说明和进度记录。涉及运行或验证的改动，
请在对应文档中记录操作方法。

- [World spawn data CLI / 世界刷新记录查询](world-spawns.md)
- [Development log / 开发记录](development-log.md)

## Branches and commits / 分支与提交

- `master`: upstream C++ baseline. / 上游 C++ 基线。
- `develop`: Rust rewrite and development documentation. / Rust 重构和开发文档。

Format / 格式: `<type>: <description>`

Use an English prefix (for example, `feat`, `fix`, `refactor`, `docs`, `test`, or `chore`)
and an English description. / 前缀和描述均使用英文。

Examples / 示例:

- `feat: Add world data reader`
- `test: Cover missing creature templates`
- `docs: Document development workflow`

## Rust CI / 持续集成

[GitHub Actions](https://github.com/wolone/azerothcore-rust/actions) checks Rust changes on pushes to
`develop` and pull requests targeting it. The workflow runs formatting checks, Clippy, unit tests,
and a CLI smoke test on a disposable MySQL 8.4 fixture. It uses no production database or repository
secrets. If the fork has Actions disabled, enable it from the repository's Actions tab first.

修改 `rust/` 或 [Rust CI 工作流](../.github/workflows/rust-ci.yml) 时，推送到 `develop` 或向
`develop` 提交 PR 会触发格式检查、Clippy、单元测试和临时 MySQL 8.4 验证。不会连接线上库，
也不需要仓库密钥。如果 fork 未启用 Actions，需要先在仓库的 Actions 页启用。
