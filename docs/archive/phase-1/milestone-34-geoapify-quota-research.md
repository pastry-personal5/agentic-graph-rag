# P1-M34 — Geoapify Credits and Reset Time

Status: Proposal

Geoapify publishes a Free allowance of 3,000 credits per day and reports usage by project in MyProjects. Free projects in the same Geoapify account share the daily allowance. M34 can show an app-local credit estimate and the next eligible lookup time when known. [Geoapify projects and quota](https://www.geoapify.com/get-started-with-maps-api/#projects-and-api-keys)

## What Geoapify exposes

| Question | Evidence |
| --- | --- |
| Where can the owner check usage? | Sign in to **MyProjects**, select the project, and open **Statistics**. The dashboard shows requests and credit usage for the selected time range and can filter by API key. Review project-wide totals when multiple keys share the project, and include other Free projects in the account when comparing usage against the Free allowance. [MyProjects help](https://myprojects.geoapify.com/help/) · [Project organization](https://myprojects.geoapify.com/help/projects/) |
| Can the app fetch a remaining-credit count? | The public OpenAPI catalog lists location services. The reverse-geocoding contract documents results and errors, including HTTP 429, without a remaining-credit field or quota response headers. No public project-usage endpoint was identified in the materials reviewed. Keep the signed-in dashboard as the provider-side reference. [OpenAPI catalog](https://apidocs.geoapify.com/open-api/) · [Reverse Geocoding OpenAPI](https://apidocs.geoapify.com/assets/openapi/specs/reverse-geocoding/reverse-geocoding-api-openapi-specs.json) |
| When do credits reset? | Geoapify describes the quota as daily. The reviewed pricing, dashboard help, and reverse-geocoding contract do not specify its boundary time or time zone. The time zone in a geocoding result describes the place returned by the lookup. [Daily quota](https://www.geoapify.com/free-maps-api/) · [Pricing](https://www.geoapify.com/pricing/) · [Reverse Geocoding response](https://apidocs.geoapify.com/docs/geocoding/reverse-geocoding/#response-object) |
| Can the app learn when to retry? | The reverse-geocoding contract uses HTTP 429 for rate or quota limits. Geoapify's Places guidance distinguishes temporary rate limiting from quota exhaustion and uses `Retry-After` in seconds when supplied. A valid value gives a retry delay for that response. Its availability on reverse geocoding and the daily reset time remain unverified. [Reverse Geocoding OpenAPI](https://apidocs.geoapify.com/assets/openapi/specs/reverse-geocoding/reverse-geocoding-api-openapi-specs.json) · [Geoapify retry guidance](https://apidocs.geoapify.com/how-to/place-discovery/retrieve-places-large-area/) |

This was a review of public documentation. Live response headers and the signed-in project's reporting time zone were not measured. An exact reset clock or provider-side count would require a published contract or clarification from Geoapify about account scope, time zone, reporting lag, and field semantics.

## Planned GUI

- In **Settings → General**, show a read-only **Geoapify usage** section. For example, show “2,580 of 3,000 credits available in this app” and “Rolling 24-hour estimate.” Other apps, devices, keys and Free projects in the same account can use the provider-side allowance. This installation shares its estimate across libraries and key changes. Link **View usage in Geoapify** to [MyProjects](https://myprojects.geoapify.com/) in the system browser.
- If local credits are insufficient for the next lookup, display the first time enough reservations will leave the rolling window. For a known provider delay, show the next eligible time after both limits allow an attempt. Use “Next lookup at …” with the system's local date and time. For a provider quota response without a known time, show “Geoapify quota reached. Retry time unavailable.” For an ambiguous HTTP 429, show “Geoapify limited requests. Retry time unavailable.” Keep the app estimate visible in Settings as local data.
- When a required lookup blocks Import or Update library, show **Stopped**, the lookup reason, and **Resume** when the app can retry. Update the display from the local ledger and provider response state. Opening Settings or progress uses zero Geoapify credits. [Stop and resume plan](milestone-34-photo-capture-place-architecture.md#automatic-stop-and-resume)
