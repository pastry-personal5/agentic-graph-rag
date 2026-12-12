# User guide

Status: Draft

Agentic Graph RAG is designed to combine photos and videos from multiple Google accounts, use AI to build a graph you can correct, and answer questions with links to supporting photos. The desktop scaffold offers a synthetic search preview. The library workflows below describe the planned v1.0.0 app. [Roadmap](roadmap.md)

## Try the search preview

Run `make dev-run-mac` from the repository root. In **Find photos**, enter `coast` and press Return to see the first page of synthetic records. Select a result, then choose **Next page** to see the remaining match. The preview runs without a database or account.

## Open your library

Start your separately installed local Neo4j service before opening the app. On first use, confirm the library to open or choose **Initialize Library** when the app identifies an empty database. The app stores accepted credentials in macOS Keychain. If the app shows a connection problem, follow the action it displays and select **Retry**. [Local library](software-architecture.md#local-library)

In **Settings**, choose the AI backends for descriptions, analysis, review, and answers. You can use one backend for all four. Remote backends receive the data needed for the tasks you assign to them. Set the default **Call limit** for new jobs here. [AI processing](product-behavior.md#ai-processing)

## Import and update Google Photos

1. In **Import**, enter the Google account and select its Google Takeout archive. Select **Start import**. Repeat for each account you want in the library.
2. For later changes, select **Open Google Photos**, sign in to the account you already imported, and open the photo or video where you want to start. In **Update library**, confirm the account and starting item, then select **Start update**.

Both jobs save AI-generated titles and descriptions. In **Browse**, choose **Capture date and time** for one or all accounts, or **Google Photos order** for a single account. [Import and timeline order](product-behavior.md#import-and-timeline-order)

## Analyze and review

1. Open **Analyze**, choose one account or all accounts, and select **Waiting items** for new or changed descriptions or **All items** to analyze completed items again. Select **Start analysis** to build the graph.
2. To check graph findings against the media and saved evidence, open **Review** and choose a set with filters, or select items in **Browse** or **Search** and choose **Review…**. Select **Start review** to apply fixes automatically.
3. Open **Changes** in the review to see the evidence and reasons for each fix. Use **Undo** on a change or **Undo all changes…** after the job stops or finishes.

Your corrections take precedence over AI findings. [AI processing](product-behavior.md#ai-processing) · [Review](product-behavior.md#review)

## Find and explore photos

In **Search**, use **Find photos** for a text query or **Ask** for a natural-language question. Open an answer citation to see the supporting photo and evidence. Use **Find similar photos** to find related items, **Show in Graph** to explore relationships, or **Correct details…** to correct the selected item. [Search, Browse, and Graph](product-behavior.md#browse-search-and-graph)

## Manage your library

Use **Confirm moves and copies** to check possible transfers between accounts. Confirmed moves keep the source record as history, which you can show with a filter. [Bulk movement between accounts](product-behavior.md#bulk-movement-between-accounts)

**Remove from library…** clears the item's local data and keeps the original in Google Photos. To make it eligible for a future import or update, open **Removed items** and select **Allow reimport**. [Import and timeline order](product-behavior.md#import-and-timeline-order)

## Manage jobs

Use **Jobs** to follow progress and call usage. One job runs at a time. **Stop** saves your place, and **Resume** puts the job at the front of the queue. **Cancel job…** ends the job and keeps what it already saved. If a job reaches its call limit, raise the limit on that job and select **Resume**. Check **Problems** for items that need attention.

To queue the next step automatically, enable **Analyze new items when done** during import or update, or **Review when done** during analysis. Set the follow-up job's call limit separately. [Job controls](product-behavior.md#jobs-and-the-job-queue) · [Automatic follow-up jobs](product-behavior.md#starting-the-next-step-automatically)

## Diagnostics

App diagnostics are planned to be stored in `~/Library/Logs/Agentic Graph RAG/` with seven-day retention. Set `AGENTIC_GRAPH_RAG_LOG_LEVEL` before launch to change the minimum log level. [Application diagnostics](phase-1/milestone-03-scaffolding-architecture.md#application-diagnostics)
