---
name: apple-design
description: Apple Human Interface Guidelines (HIG) reference for designing or reviewing UI on iOS, iPadOS, macOS, watchOS, visionOS, tvOS. Use when the user asks how a screen, navigation structure, or interaction should be designed to feel native on an Apple platform; whether a design follows Apple's guidelines; which system control to use in SwiftUI/UIKit; how to set a color, font, spacing, or animation; how to design an app icon or pick an SF Symbol; how to use Liquid Glass; or how to design for accessibility — including when the user never says "HIG" or "Apple design guidelines".
---

# Apple Design (Apple Human Interface Guidelines reference skill)

This skill distills Apple's official design resources (`developer.apple.com/design/`) into reference material, so you can give interface design and review advice for iOS / iPadOS / macOS / watchOS / visionOS / tvOS apps that is grounded in current official guidance.

## Grounded, or guessing

Every specific claim you make — a point value, a contrast ratio, a component's official name, an API name — is either **grounded** (you read it in a `references/` file, or you just fetched the official page) or a **guess** (training memory). The HIG is retuned almost every year around WWDC, and June 2025 replaced the materials, icon, and control-appearance system with Liquid Glass, so training memory likely predates that change or mixes specs across platforms. State guesses as guesses; when a claim can't be grounded, say so and hand the user the official URL. Qualitative advice ("keep the primary action reachable one-handed") doesn't need this treatment — numbers, official names, and specs do.

## How to use this skill

Identify the **target platform(s)** first: ergonomics, input methods, and component conventions differ substantially, so read the relevant section of [references/platforms.md](references/platforms.md) before carrying an iPhone-shaped assumption over to Apple Watch or Vision Pro.

### Designing something new

Route by topic with the reference index below. Every number, component name, and API name in the answer must be grounded, and each recommendation must carry its rationale — the concrete official reason ("so the control stays comfortable to hit at Apple's default size"), not "because Apple says so"; [references/principles.md](references/principles.md) supplies the reasoning frame. When the user is ready to produce design files or prototypes, point to [references/resources.md](references/resources.md) instead of having them redraw standard system controls.

### Reviewing an existing design

Walk **all eight principles** in [references/principles.md](references/principles.md) in order, giving each an explicit verdict: conforms / violated (naming the specific element) / not applicable here. Then check the specs the review touches — hit targets, type sizes, contrast, safe areas — against [references/accessibility.md](references/accessibility.md) and [references/layout.md](references/layout.md). Done when all eight carry a verdict, including the ones that turned out fine, and every spec cited is grounded.

### Looking up one fact

Start with the reference index. When it doesn't cover the component you need, or the user needs an exact point value or API name, open the matching URL from [references/hig-sitemap.md](references/hig-sitemap.md). HIG pages are JavaScript-rendered single-page apps, so a plain WebFetch often captures only the page title; if a fetch comes back suspiciously short, switch to a browser tool (navigate → wait 1-2s → get the page text). If it still fails, give the user the URL and say the content wasn't retrieved — never fabricate it from training knowledge.

tvOS has no platform summary in this skill; use the `designing-for-tvos` URL in [references/hig-sitemap.md](references/hig-sitemap.md). Its specs are in the accessibility, typography, and layout reference files.

## Reference file index

| File | Contents |
|---|---|
| [references/principles.md](references/principles.md) | Full explanation of the eight design principles and how to apply them |
| [references/platforms.md](references/platforms.md) | Device characteristics, ergonomics, and best practices for iOS/iPadOS/macOS/watchOS/visionOS |
| [references/materials-color.md](references/materials-color.md) | The full rules for Materials, Liquid Glass, and the Color system |
| [references/typography-symbols.md](references/typography-symbols.md) | Font families, Dynamic Type, and SF Symbols rendering modes/weights/animations |
| [references/layout.md](references/layout.md) | Visual hierarchy, size classes, safe areas, adaptability |
| [references/accessibility.md](references/accessibility.md) | **Authoritative specs table** (type sizes, control sizes, contrast) plus guidance across the five accessibility dimensions |
| [references/components.md](references/components.md) | Best practices for Buttons, Tab bars, Sidebars, Lists/Tables, Toolbars |
| [references/app-icons.md](references/app-icons.md) | Layered icon design, the Icon Composer workflow, Liquid Glass icon appearances |
| [references/patterns-gestures.md](references/patterns-gestures.md) | Gesture design principles, standard per-platform gestures, common interaction patterns |
| [references/resources.md](references/resources.md) | Official UI Kits, fonts, SF Symbols, Icon Composer, and other downloads |
| [references/hig-sitemap.md](references/hig-sitemap.md) | Full URL index of the HIG, for looking up anything this skill doesn't already cover |

## A note on quoting official content

HIG text is copyrighted by Apple. When explaining something to a user, **paraphrase the core rule and rationale in your own words** rather than pasting large blocks of the original text. When exact wording matters (e.g. for marketing copy or legal-adjacent language), hand the user the official URL and let them read the source themselves rather than reproducing it verbatim in your reply.
