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
