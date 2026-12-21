# P2-M21 — Web Search Provider Research

Status: Active

This research compares the APIs, storage rights and operating costs for Analyze web research. First-party sources were checked on 2026-12-20. Live qualification is on hold by owner direction.

## Recommendation summary

| Mode | Recommendation | Alternative | Gate |
|---|---|---|---|
| Text | Tavily Search (`basic`) | You.com Web Search, contingent on contractual clarification | Tavily explicitly permits local reuse. Confirm the applicable account terms, regional access and query handling, and qualify the request before rollout. |
| Visual | Google Cloud Vision API `images:annotate` with `WEB_DETECTION` | None currently qualified | Google's official online API documents image processing in memory and no training use, but this research did not find an explicit right to retain/reuse response data as P2-M21 requires. Obtain written confirmation for durable excerpts/results or revise evidence retention with owner approval. |

These are candidate recommendations, not provider selections. Neither mode is ready for implementation. Provider comparative accuracy and latency are unmeasured; do not infer them from marketing claims.

## Text candidates

### Tavily Search

**Local retention and reuse.** Tavily's published interpretation of its platform terms permits keeping URLs, titles, snippets and other result data on the user's device, using cached results for reanalysis, and including them in private backups. It describes no maximum retention period or provider-imposed deletion on account closure. Source publishers retain their rights. For P2-M21, keep only permitted bounded snapshots and the precise supporting excerpts, with source title, URL, provider and retrieval time. Apply the app's own freshness, item removal and evidence lifecycle rules. Where an excerpt cannot be kept, omit it from persistent evidence. Tavily's guidance allows private benchmarking and requires written consent to share Tavily performance measurements outside the organization. See [platform terms](https://www.tavily.com/terms), [output retention](https://help.tavily.com/articles/1612400809-storing-caching-retaining-output), [attribution and publisher rights](https://help.tavily.com/articles/4716869118-attribution-third-party-content-rights) and [benchmarking guidance](https://help.tavily.com/articles/4937829276-benchmarking-performance-disclosure).

**Request to qualify.** Use JSON `POST https://api.tavily.com/search` with an account API key in the bearer authorization header. Start with `topic=general`, `search_depth=basic`, `max_results=5`, `chunks_per_source=1`, `auto_parameters=false`, `include_answer=false`, `include_raw_content=false`, `include_images=false` and `include_usage=true`. Use the validated UTF-8 query and an optional language boost. Tavily supports a strict language filter, but boosting lets an original-language source surface for a translated query. Leave country bias and forced live fetch unset for the baseline. The endpoint allows up to 20 results. Basic mode returns source chunks with a target length of about 500 characters, which can be longer when chunks join. Apply a local byte cap. Parse result URL, title and content, then validate the cited span within a single chunk. Confirm source fidelity in qualification. Tavily's `ultra-fast` mode returns summaries, so exclude it from literal evidence trials. This REST shape needs no vendor SDK. See the [Search API reference](https://docs.tavily.com/documentation/api-reference/endpoint/search).

**Query processing.** Tavily primarily uses its own index and discloses possible forwarding to third-party search index providers. Its platform terms allow use of inputs to provide and improve services. Section 6.5 separately allows training uses for inputs and outputs of its AI Functionality. The reviewed sources do not establish a default retention duration or a no-training guarantee for the exact global Search request. Tavily advertises optional enterprise zero data retention and a separate EU endpoint with EU query processing. Account and billing systems remain in the US under the EU option. Confirm signup and billing availability from South Korea and the actual processing and logging terms for the account before enabling Analyze queries. See the [platform terms](https://www.tavily.com/terms), [privacy policy](https://www.tavily.com/privacy), [enterprise offering](https://www.tavily.com/enterprise) and [EU query residency](https://www.tavily.com/eu).

**Quotas and failures.** Basic, Fast and Ultra-fast cost one vendor credit each and Advanced costs two. Published limits are 100 requests/minute on Researcher and 1,000 with pay-as-you-go enabled, shared across account or organization keys. `/usage` reports usage and limits. Treat HTTP 429 as throttling and honor `Retry-After` when present. Distinguish 432 plan limits, 433 spending limits, 401 credentials, malformed replies and successful empty results. A 434 can occur when a free plan requests live fetching under load. Keep retries under P2-M21 dispatch accounting, with a bounded app timeout and no implicit retries. Actual latency, billing on failure and retry behavior remain to be measured. See [credits](https://docs.tavily.com/documentation/api-credits), [rate limits](https://docs.tavily.com/documentation/rate-limits), [error codes](https://help.tavily.com/articles/8645538886-understanding-http-errors) and the [API changelog](https://docs.tavily.com/changelog).

### Other indexed web search APIs

| Provider | API and list price | What the published terms establish |
|---|---|---|
| You.com Web Search | API key in `X-API-Key`, web and news results with snippets, country and language targeting, up to 100 results. $5 per 1,000 base calls. | The API guide recommends caching frequent queries. The AUP requires authorization to store significant portions for reuse and preservation of supplied attribution. Ask whether a bounded local cache, reuse across jobs and durable cited snippets fit the applicable plan. [API guide](https://you.com/docs/guides/search) · [AUP](https://you.com/aup) · [pricing](https://about.you.com/pricing) |
| Exa Search | Ranked URLs and optional highlights or page content. Lite starts at $4 per 1,000 requests. | Standard terms restrict copying obtained information except as expressly permitted. The reviewed terms do not establish permission for the planned durable cache and evidence. [API overview](https://exa.ai/docs/admin/faqs) · [terms, §4.2](https://exa.ai/assets/Exa_Labs_Terms_of_Service.pdf/#page=3) · [pricing](https://exa.ai/pricing/) |
| Parallel Search | Ranked URLs with excerpts. Search modes start at $1 per 1,000 requests. | Standard terms §2(c)(xi) restrict diverting searches by reusing past output. Parallel describes broader storage rights for its Google Cloud offering, which has separate terms. Treat it as a separate candidate if that procurement route is acceptable. [Standard terms](https://parallel.ai/customer-terms) · [Search modes](https://docs.parallel.ai/search/modes) · [Google Cloud offering](https://parallel.ai/blog/google-cloud-partnership) |

### Brave Search API

The supported endpoint is `GET`/`POST https://api.search.brave.com/res/v1/web/search`, authenticated with `X-Subscription-Token`. The response provides web results and snippets; it does not itself establish that a snippet is a durable citation. The current Search plan page advertises $5 per 1,000 requests and $5 monthly credits, and a 50 queries/second capacity. Billing and quota details should be rechecked at setup. Brave's API privacy notice says submitted query logs may be kept for up to 90 days; enterprise Zero Data Retention is an option subject to legal obligations. Most decisively, the current API FAQ says retaining any received API data is prohibited, while the pricing page says storage rights are available with a custom plan. P2-M21's cache and immutable cited excerpts therefore require a negotiated storage-rights plan. This service processes user queries in Brave's US-based service; the app must disclose that enabled searches send sanitized text.

Sources: [Web Search endpoint](https://api-dashboard.search.brave.com/documentation/services/web-search), [authentication](https://api-dashboard.search.brave.com/documentation/guides/authentication), [pricing](https://brave.com/search/api/), [API privacy notice](https://api-dashboard.search.brave.com/documentation/resources/privacy-notice), [data usage FAQ](https://api-dashboard.search.brave.com/documentation/resources/help-feedback).

### SerpApi

SerpApi offers a programmatic Google/Bing/etc. search intermediary. Published monthly plans range from $25 for 1,000 searches to $725 for 100,000; its pricing page also advertises a 250-search free tier. The relevant result family, region-specific service availability, retention permissions for received result data, and exact commercial rights need direct confirmation before use. Because it intermediates other search engines and plan terms vary, it is a less suitable default than a first-party independent index unless it can document both the required retention rights and stable result semantics.

SerpApi also offers its own Search Index in preview. The published provider-side retention period of 31 days and optional ZeroTrace mode describe SerpApi's storage, and the Legal Shield covers eligible collection activity. The reviewed sources do not establish permission for the app's durable reuse of third-party excerpts. See [Google Search API](https://serpapi.com/search-api), [Search Index preview](https://serpapi.com/search-index-api), [terms and privacy policy](https://serpapi.com/legal) and [pricing](https://serpapi.com/pricing).

### Candidates not recommended

Microsoft's standalone Bing Search APIs were retired on 2025-08-11; the announced replacement, Grounding with Bing Search, is part of Azure AI Agents and does not match P2-M21's independent raw lookup adapter contract. Do not plan a legacy Bing Search API integration.

Source: [Microsoft lifecycle notice](https://learn.microsoft.com/en-us/lifecycle/announcements/bing-search-api-retirement).

## Visual candidates

### Google Cloud Vision Web Detection

The supported request is `POST https://vision.googleapis.com/v1/images:annotate` with `WEB_DETECTION`; send re-encoded image bytes inline, not a signed URL. Results can include web entities, pages, full/partial matching images, and visually similar images. Set a bounded `maxResults`; the API's general limit is 20 MB per image and 10 MB JSON request (base64 expansion matters). The pricing page lists the first 1,000 Web Detection units free, then $3.50 per 1,000 in the first tier. A single image feature is the provider billing unit; P2-M21 charges one app unit per submitted search regardless of provider billing. The standard online operation processes image data in memory and does not persist it to disk; Google says request content is not used to train/improve Vision and is not made public. The documentation does not by itself resolve whether returned results/snippets may be cached and retained as immutable local evidence; require written terms clarification. Cloud project billing and credentials are required. Region-specific endpoint/data processing assurances should be verified in the owner's project before enabling uploads.

Sources: [Web Detection request](https://docs.cloud.google.com/vision/docs/detecting-web), [data usage FAQ](https://docs.cloud.google.com/vision/docs/data-usage), [limits](https://docs.cloud.google.com/vision/quotas), [pricing](https://cloud.google.com/vision/pricing).

No comparable visual provider was established in this pass with an official image-search API, clear image handling terms, and adequate retention rights. Google returns candidate matches, not proof that a photo depicts the named entity; M15/M20 local evidence and identity rules remain necessary.

## Cost model for 100,000 items

### Text search

USD estimates for a single billing month. The baseline assumes one Basic search per searched item, zero cache hits, no second page or retries, and no paid extraction. The second scenario assumes 20% local cache hits, with one explicit retry on 5% of cache misses. It models each retry as billable. Both pay-as-you-go columns apply the 1,000 monthly Researcher credits before the $0.008 per-credit rate. The last column uses the cheapest published monthly subscription with sufficient included credits for the baseline where that costs less than pay-as-you-go.

| Incidence | Baseline calls | Tavily pay-as-you-go baseline | Calls with cache and retries | Tavily pay-as-you-go with cache and retries | Lowest listed Tavily baseline estimate |
|---:|---:|---:|---:|---:|---:|
| 1% | 1,000 | $0 | 840 | $0 | $0 |
| 5% | 5,000 | $32 | 4,200 | $25.60 | $32 |
| 10% | 10,000 | $72 | 8,400 | $59.20 | $72 |
| 100% | 100,000 | $792 | 84,000 | $664 | $500 (Growth) |

Each separately submitted search consumes one app allowance unit even on a free plan. A provider Settings test consumes one Basic vendor credit outside the Analyze job. Direct page retrieval adds network traffic and runs under its own bounds. Tavily Extract has separate credit pricing and is outside this request shape. Compare plan limits, overages and billing dates before purchase. See [Tavily pricing](https://www.tavily.com/pricing) and [plan and credit details](https://docs.tavily.com/documentation/api-credits).

### Earlier Brave and visual estimates

Assumptions: one provider request per searched item, no cache hits, no retries/pagination, and no extra page retrieval. App metering is one unit per submitted search, independent of provider pricing. Each mode's incidence is priced separately.

| Incidence | Requests | Brave Web at $5/1,000 | Vision Web Detection at $3.50/1,000 after free 1,000 |
|---:|---:|---:|---:|
| 1% | 1,000 | $5 gross; covered by listed monthly credit | $0 |
| 5% | 5,000 | $25 gross; $20 after one $5 credit | $14 |
| 10% | 10,000 | $50 gross; $45 after one $5 credit | $31.50 |
| 100% | 100,000 | $500 gross; $495 after one $5 credit | $346.50 |

The Brave column is illustrative only because standard terms bar retention. Credits, exact tier rates, taxes, currency and provider billing may change. SerpApi's published plan comparison is $25 / 1,000, $75 / 5,000, $150 / 15,000, and $725 / 100,000 searches per month. These subscription tiers are not directly comparable to per-request pricing. Direct page retrieval is not included; it must remain a separate bounded request with no provider search unit but subject to network costs. Explicit provider tests can consume vendor quota outside job usage.

## Qualification protocol and decision criteria

### Text search pilot

Use the same query, language hint and five-result limit for each eligible text API. These text fixtures use public names and original query strings. They need no image uploads or copies of the reference pages.

| Case | Query | Language | Expected finding and reference |
|---|---|---|---|
| Landmark | `수원 화성 유네스코 세계유산` | `ko` | Identify the fortress in Suwon. [VisitKorea](https://english.visitkorea.or.kr/svc/whereToGo/locIntrdn/rgnContentsView.do?vcontsId=94415) · [UNESCO](https://whc.unesco.org/en/list/817/) |
| Product model | `DMG-01 portable console manufacturer` | `en` | Identify Nintendo's Game Boy model DMG-01. [Science Museum Group catalogue](https://collection.sciencemuseumgroup.org.uk/objects/co8184133/nintendo-game-boy) |
| Brand label | `五粮液 宜宾 公司名称` | `zh` | Identify the Yibin company associated with the label. [Wuliangye Group](https://wuliangye.com.cn/en/about/Introduce.html) · [issuer filing](https://disc.static.szse.cn/disc/disk03/finalpage/2025-04-26/e366c663-84d0-4700-a59a-00a7d6412d48.PDF#page=6) |
| Poster identity | `Musée d’Orsay ancienne gare histoire` | `fr` | Establish the museum's link to the former station. A poster bearing its name provides no capture-location evidence. [Musée d’Orsay history](https://www.musee-orsay.fr/en/node/60) |
| Ambiguous label | `Orsay` | unset | Multiple plausible referents. The query alone gives no basis to settle the item's identity. |
| Invented label | `Renvix-701Q quartz ferry museum` | `en` | Synthetic negative with no intended entity. Related results must leave identity unresolved. |

Record top-1 and top-5 useful results out of the four named cases, authoritative-source coverage, and false confident identifications out of the two negative cases. Repeat the queries on a second day to record result changes. For each run log latency, response class and credits where available. Compare candidate literal snippets with the source and record the number of inspected excerpts that are contiguous and verifiable. Exercise a Unicode variant of the French query using a straight apostrophe. Score successful empty results separately from failures. This small pilot checks the request and scoring method. Use a larger corpus and set acceptance thresholds before judging comparative quality.

### Broader qualification

Before trials, prepare a licensed/public corpus manifest with source, language, target, image/crop, expected ambiguity, and distractors. Include labels/brands, landmarks, products, non-English names, whole/cropped images, near-duplicates, posters/replicas, generic scenes and no-match cases. Run identical inputs and result limits. Report top-1/top-5 useful ID and official-source rates, false confident matches on distractors/no-match, Unicode handling, empty/failure behavior, latency, repeatability, counts and category denominators. Establish the numeric pass thresholds with the owner before observing results. Do not upload private library images.

Selection requires: supported programmatic API; owner-region access; acceptable exact request/response and cost; documented image/query handling; explicit permission for the planned cache and cited-excerpt retention/reuse; rate limits and credential setup compatible with settings; and qualification results against the corpus. No accuracy measurements were run, and provider credentials/paid trial authorization are not present in this workspace.

## Open owner choices

1. For text search, select a provider and the acceptable account query handling. Tavily is the lead based on its published retention guidance. Selection and live qualification are pending.
2. For visual search, approve seeking Google Cloud's written clarification on retention/reuse of returned Web Detection results, or choose a different provider.
3. The owner directed paid and credentialed trials to wait for separate authorization.

Until these are resolved, implementation remains gated by the existing P2-M21 owner decision.
