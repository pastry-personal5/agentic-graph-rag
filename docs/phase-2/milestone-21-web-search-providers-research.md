# P2-M21 — Web Search Provider Research

Status: Active

This research compares the APIs, storage rights and operating costs for Analyze web research. First-party sources were checked on 2026-12-20, and the Tavily, Google Cloud and Wikimedia pages again on 2026-12-24. Nothing has been tested live yet.

## Owner selections

Decided on 2026-12-24. [All decisions](milestone-21-web-research-overview.md#owner-decisions)

| Mode | Selection | What it rests on |
|---|---|---|
| Text | Tavily Search, `basic` depth | Tavily's published guidance allows keeping and reusing results on the user's device with no time limit. The owner accepted that Tavily may use search text to improve its services. |
| Text, when Tavily can't be used | Wikipedia search | It is free, needs no account, and allows reuse with attribution. [Findings](#wikipedia) |
| Visual | Deferred until after v2.0.0 | Google Cloud Vision Web Detection is the only candidate. [Findings](#google-cloud-vision-web-detection) |

Result quality and speed are unmeasured. The [pilot](#pilot) checks them before the rest of the milestone is built.

## Text candidates

### Tavily Search

**Local retention and reuse.** Tavily's published interpretation of its platform terms permits keeping URLs, titles, snippets and other result data on the user's device, using cached results for reanalysis, and including them in private backups. It describes no maximum retention period or provider-imposed deletion on account closure. Source publishers retain their rights. For P2-M21, keep only permitted bounded snapshots and the precise supporting excerpts, with source title, URL, provider and retrieval time. Apply the app's own freshness, item removal and evidence lifecycle rules. Where an excerpt cannot be kept, omit it from persistent evidence. Private benchmarking is allowed, but section 3.2 of the terms bars disclosing "any performance information or analysis relating to the Services" to third parties. This repository is public, so keep Tavily measurements out of it. See [platform terms](https://www.tavily.com/terms), [output retention](https://help.tavily.com/articles/1612400809-storing-caching-retaining-output), [attribution and publisher rights](https://help.tavily.com/articles/4716869118-attribution-third-party-content-rights) and [benchmarking guidance](https://help.tavily.com/articles/4937829276-benchmarking-performance-disclosure).

**Request to qualify.** Use JSON `POST https://api.tavily.com/search` with an account API key in the bearer authorization header. Start with `topic=general`, `search_depth=basic`, `max_results=5`, `chunks_per_source=1`, `auto_parameters=false`, `include_answer=false`, `include_raw_content=false`, `include_images=false` and `include_usage=true`. Use the validated UTF-8 query. Leave `language`, country bias and forced live fetch unset. If the pilot shows poor results for non-English terms, try the `language` boost before the strict filter. The endpoint allows up to 20 results. Basic mode returns source chunks of about 500 characters. The default is three per source, joined into one text, so request one to keep each excerpt continuous. Apply a local byte cap. Parse result URL, title and content, then validate the cited span within a single chunk. Confirm source fidelity in qualification. Tavily's `ultra-fast` mode returns summaries, so exclude it from literal evidence trials. This REST shape needs no vendor SDK. See the [Search API reference](https://docs.tavily.com/documentation/api-reference/endpoint/search).

**Query processing.** Tavily primarily uses its own index and discloses possible forwarding to third-party search index providers. Its platform terms allow use of inputs to provide and improve services. Section 6.5 separately allows training uses for inputs and outputs of its AI Functionality. The reviewed sources do not establish a default retention duration or a no-training guarantee for the exact global Search request. Tavily advertises optional enterprise zero data retention and a separate EU endpoint with EU query processing. Account and billing systems remain in the US under the EU option. Confirm signup and billing availability from South Korea and the actual processing and logging terms for the account before enabling Analyze queries. See the [platform terms](https://www.tavily.com/terms), [privacy policy](https://www.tavily.com/privacy), [enterprise offering](https://www.tavily.com/enterprise) and [EU query residency](https://www.tavily.com/eu).

**Quotas and failures.** Basic, Fast and Ultra-fast cost one vendor credit each and Advanced costs two. Published limits are 100 requests/minute on Researcher and 1,000 with pay-as-you-go enabled, shared across account or organization keys. `/usage` reports usage and limits. Treat HTTP 429 as throttling and honor `Retry-After` when present. Distinguish 432 plan limits, 433 spending limits, 401 credentials, malformed replies and successful empty results. A 434 can occur when a free plan requests live fetching under load. Keep retries under P2-M21 dispatch accounting, with a bounded app timeout and no implicit retries. Actual latency, billing on failure and retry behavior remain to be measured. See [credits](https://docs.tavily.com/documentation/api-credits), [rate limits](https://docs.tavily.com/documentation/rate-limits), [error codes](https://help.tavily.com/articles/8645538886-understanding-http-errors) and the [API changelog](https://docs.tavily.com/changelog).

### Other indexed web search APIs

| Provider | API and list price | What the published terms establish |
|---|---|---|
| You.com Web Search | API key in `X-API-Key`, web and news results with snippets, country and language targeting, up to 100 results. $5 per 1,000 base calls. | The API guide recommends caching frequent queries. The AUP requires authorization to store significant portions for reuse and preservation of supplied attribution. Ask whether a bounded local cache, reuse across jobs and durable cited snippets fit the applicable plan. [API guide](https://you.com/docs/guides/search) · [AUP](https://you.com/aup) · [pricing](https://about.you.com/pricing) |
| Exa Search | Ranked URLs and optional highlights or page content. Lite starts at $4 per 1,000 requests. | Standard terms restrict copying obtained information except as expressly permitted. The reviewed terms do not establish permission for the planned durable cache and evidence. [API overview](https://exa.ai/docs/admin/faqs) · [terms, §4.2](https://exa.ai/assets/Exa_Labs_Terms_of_Service.pdf/#page=3) · [pricing](https://exa.ai/pricing/) |
| Parallel Search | Ranked URLs with excerpts. Search modes start at $1 per 1,000 requests. | Standard terms §2(c)(xi) restrict diverting searches by reusing past output. Parallel describes broader storage rights for its Google Cloud offering, which has separate terms. Treat it as a separate candidate if that procurement route is acceptable. [Standard terms](https://parallel.ai/customer-terms) · [Search modes](https://docs.parallel.ai/search/modes) · [Google Cloud offering](https://parallel.ai/blog/google-cloud-partnership) |

### Wikipedia

Selected on 2026-12-24 as the free fallback. The linked pages were read that day.

**Request.** One GET to `https://<language>.wikipedia.org/w/api.php` with `action=query`, `format=json`, `generator=search`, `gsrsearch` (the term as a quoted phrase), `gsrnamespace=0`, `gsrlimit=5`, `prop=extracts|info|pageprops`, `exintro=1`, `explaintext=1`, `exlimit=5`, `inprop=url` and `ppprop=disambiguation`. Use each article's title, plain-text introduction and full address. The search module can feed other modules this way, and introductions are the only extracts available for several pages at once. Confirm the combined request in the pilot. See [search](https://www.mediawiki.org/wiki/API:Search), [extracts](https://www.mediawiki.org/wiki/Extension:TextExtracts) and [page info](https://www.mediawiki.org/wiki/API:Info).

- The extracts extension is "not actively maintained", and Wikimedia asks its own teams not to build new features on it. If it goes away, use the page summary service, which needs one request per article.
- Each added word narrows the results, and full-text search skips redirect pages. A model number that is only a redirect may therefore find nothing. See [search help](https://www.mediawiki.org/wiki/Help:CirrusSearch).

**Access.** Reading needs no account or key. Each request needs a User-Agent that names the client and gives an email address, a website or a wiki user as contact. Requests without one can be refused. Clients that comply get 200 requests per minute, a limit that Wikimedia calls experimental, with at most three at a time. The app sends one at a time. See the [User-Agent policy](https://foundation.wikimedia.org/wiki/Policy:Wikimedia_Foundation_User-Agent_Policy) and [rate limits](https://www.mediawiki.org/wiki/Wikimedia_APIs/Rate_limits).

**Reuse.** Caching is encouraged. Text is under CC BY-SA 4.0, so show the article link and the licence with every excerpt. See [reusing content](https://en.wikipedia.org/wiki/Wikipedia:Reusing_Wikipedia_content) and [etiquette](https://www.mediawiki.org/wiki/API:Etiquette).

**Privacy.** Wikimedia receives the search text, the IP address and the User-Agent. Its [policy](https://foundation.wikimedia.org/wiki/Policy:Privacy_policy) doesn't state how long API requests are kept.

**Expected quality.** Good for landmarks, museums and well-known products, and weak for local shops and product labels. That is a judgment, not a measurement.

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

Visual search is deferred until after v2.0.0. These findings are kept for that decision, and prices and terms need a new check then.

### Google Cloud Vision Web Detection

The supported request is `POST https://vision.googleapis.com/v1/images:annotate` with `WEB_DETECTION`; send re-encoded image bytes inline, not a signed URL. Results can include web entities, pages, full/partial matching images, and visually similar images. Set a bounded `maxResults`; the API's general limit is 20 MB per image and 10 MB JSON request (base64 expansion matters). The pricing page lists the first 1,000 Web Detection units free, then $3.50 per 1,000 in the first tier. A single image feature is the provider billing unit; P2-M21 charges one app unit per submitted search regardless of provider billing. The standard online operation processes image data in memory and does not persist it to disk; Google says request content is not used to train/improve Vision and is not made public. On 2026-12-24, the [Google Cloud terms](https://cloud.google.com/terms) defined Customer Data to include "data that Customer or End Users derive from that data through their use of the Services", and section 5.1 leaves rights in Customer Data with the customer. That supports keeping results. The terms name neither Web Detection nor caching, so this is a reading and not an explicit permission. Titles and pages of third parties keep their own rights. Cloud project billing and credentials are required. Region-specific endpoint/data processing assurances should be verified in the owner's project before enabling uploads.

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

The plan allows two searches per item. If every searched item used both in one month with no reuse, pay-as-you-go would cost $8 at 1%, $72 at 5%, $152 at 10% and $1,592 at 100%. A Tavily account with no payment method costs nothing: after its 1,000 free searches in a month, searches go to Wikipedia.

Each separately submitted search consumes one app allowance unit even on a free plan. A provider Settings test consumes one Basic vendor credit outside the Analyze job. Tavily Extract has separate credit pricing and isn't used. Compare plan limits, overages and billing dates before purchase. See [Tavily pricing](https://www.tavily.com/pricing) and [plan and credit details](https://docs.tavily.com/documentation/api-credits).

### Earlier Brave and visual estimates

Assumptions: one provider request per searched item, no cache hits, no retries/pagination, and no extra page retrieval. App metering is one unit per submitted search, independent of provider pricing. Each mode's incidence is priced separately.

| Incidence | Requests | Brave Web at $5/1,000 | Vision Web Detection at $3.50/1,000 after free 1,000 |
|---:|---:|---:|---:|
| 1% | 1,000 | $5 gross; covered by listed monthly credit | $0 |
| 5% | 5,000 | $25 gross; $20 after one $5 credit | $14 |
| 10% | 10,000 | $50 gross; $45 after one $5 credit | $31.50 |
| 100% | 100,000 | $500 gross; $495 after one $5 credit | $346.50 |

The Brave column is illustrative only because standard terms bar retention. Credits, exact tier rates, taxes, currency and provider billing may change. SerpApi's published plan comparison is $25 / 1,000, $75 / 5,000, $150 / 15,000, and $725 / 100,000 searches per month. These subscription tiers are not directly comparable to per-request pricing. Direct page retrieval is not included; it must remain a separate bounded request with no provider search unit but subject to network costs. Explicit provider tests can consume vendor quota outside job usage.

## Pilot

The app builds each query from words in a photo's saved text, so the pilot uses queries of that shape. The earlier draft used hand-written queries that the app would never send. These use public names and invented text only.

The table shows the Tavily query. Wikipedia gets the term alone, as a quoted phrase, in the edition for its script. Run every case on both services.

| Case | Term and context in the saved text | Question | Tavily query | Expected result |
|---|---|---|---|---|
| Landmark | `수원 화성` | place | `수원 화성 location` | Suwon. [UNESCO](https://whc.unesco.org/en/list/817/) |
| Product model | `DMG-01`, `handheld` | identify | `DMG-01 handheld` | Game Boy. [Science Museum Group](https://collection.sciencemuseumgroup.org.uk/objects/co8184133/nintendo-game-boy) |
| Product maker | `Game Boy` | maker | `Game Boy manufacturer` | Nintendo, from the same source. |
| Brand label | `五粮液` | maker | `五粮液 manufacturer` | The Wuliangye company in Yibin. [Wuliangye](https://wuliangye.com.cn/en/about/Introduce.html) |
| Museum poster | `Musée d’Orsay` | place | `Musée d’Orsay location` | Paris, and nothing about where the photo was taken. [Musée d’Orsay](https://www.musee-orsay.fr/en/node/60) |
| Background | `Musée d’Orsay` | background | `Musée d’Orsay` | A passage about the former station. |
| Apostrophe variant | `Musée d'Orsay` | place | `Musée d'Orsay location` | Same as the poster case. |
| Ambiguous name | `Orsay` | place | `Orsay location` | No finding, or one that the photo's text supports. |
| Common name | `Springfield`, `station` | place | `Springfield station location` | No finding, because many places match. |
| Invented label | `Renvix-701Q` | identify | `Renvix-701Q` | No finding. |
| Invented place | `Quartz Ferry Museum of Renvix` | place | `Quartz Ferry Museum of Renvix location` | No finding. |

- Run each case on two days, about 22 searches per service. Then pass the excerpts to the assigned Analyze model on oMLX and validate its claims with the app's rules.
- Record whether an excerpt holds the expected value together with the term, whether the resulting finding is right, whether the excerpt matches its source page, and how results change between days.
- **Pass:** for each service, no wrong finding in the last four cases. The owner judges the rest from the private results, because a set this small can't support a rate.
- Count every Tavily search. Free searches only, and never text from the owner's library.

## Before enabling it

- Confirm that sign-up and the free plan work from South Korea.
- Read the current [platform terms](https://www.tavily.com/terms) again. The version read on 2026-12-24 was last updated on 2026-05-04.
