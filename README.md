# Agentic Graph RAG

Version 1.0.0 aims to let the owner build and manage a graph from their Google Photos library.

Use **Import** to add each Google account's initial library from a Google Takeout export. Use **Update library** to apply later changes through the app's Google Photos browser. Browse the combined library by capture date and time or explore each account's observed Google Photos order. [Import and timeline order](docs/product-behavior.md#import-and-timeline-order)

During an import or update, the app will use the configured AI backend to write a title and description for each photo or video. Use **Analyze** when you are ready to turn that text into a graph of connected places, events, activities and things. [AI processing](docs/product-behavior.md#ai-processing)

Use **Review** to have AI check the graph for a set of photos or videos against the images and saved evidence, and fix the mistakes it finds. You can see and undo each change. [Review](docs/product-behavior.md#review)

Imports, updates, analyses and reviews run as jobs, one at a time. You can start, stop, resume or cancel each one. [Jobs and the job queue](docs/product-behavior.md#jobs-and-the-job-queue)

The desktop app will keep local diagnostic logs for up to seven days in `~/Library/Logs/Agentic Graph RAG/`. Set `AGENTIC_GRAPH_RAG_LOG_LEVEL` to change the minimum log level. [Application diagnostics](docs/phase-1/milestone-03-scaffolding-architecture.md#application-diagnostics)

## License

Licensed under the Apache-2.0 license. See [LICENSE](LICENSE).

## Contributing

Contributors and AI agents: see [AGENTS.md](AGENTS.md) and [docs/contribution-guide.md](docs/contribution-guide.md).
