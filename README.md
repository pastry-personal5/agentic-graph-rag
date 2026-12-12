# Agentic Graph RAG

Version 1.0.0 aims to let the owner build and manage a graph from their Google Photos library.

Use **Import** to add each Google account's initial library from a Google Takeout export. Use **Update library** to apply later changes through the app's Google Photos browser. Browse the combined library by capture date and time or explore each account's observed Google Photos order. [Import and timeline order](docs/product-behavior.md#import-and-timeline-order)

During an import or update, the app will use the configured AI backend to describe each photo or video, then use that description to extract multiple supported graph triples for the item. [AI processing](docs/product-behavior.md#ai-processing)

The desktop app will keep local diagnostic logs for up to seven days in `~/Library/Logs/Agentic Graph RAG/`. Set `AGENTIC_GRAPH_RAG_LOG_LEVEL` to change the minimum log level. [Application diagnostics](docs/phase-1/milestone-03-scaffolding-architecture.md#application-diagnostics)

## License

Licensed under the Apache-2.0 license. See [LICENSE](LICENSE).

## Contributing

Contributors and AI agents: see [AGENTS.md](AGENTS.md) and [docs/contribution-guide.md](docs/contribution-guide.md).
