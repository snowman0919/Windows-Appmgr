# AGENTS.md

## Project goal
This project is a Windows-first Rust desktop application for virtually organizing desktop items into user-defined categories and accessing them through a popup launcher.

## Core principles
- Do not physically move user files by default
- Treat categorization as virtual metadata
- Keep MVP focused on desktop items only
- Prioritize fast popup access and maintainable structure
- Build runnable increments

## Technical priorities
1. Correct internal data model
2. Reliable desktop scanning
3. Local persistence
4. Usable manager UI
5. Fast popup UX
6. File watching and sync

## Coding style
- Prefer simple, readable Rust
- Avoid unnecessary abstraction
- Use explicit error handling
- Keep modules cohesive
- Make Windows assumptions explicit
- Do not add major dependencies without clear benefit

## MVP boundaries
Include:
- desktop scan
- category assignment
- popup launcher
- manager window
- local persistence

Exclude for now:
- uninstall management
- system-wide installed app inventory
- file moving
- registry cleanup
- cloud sync
