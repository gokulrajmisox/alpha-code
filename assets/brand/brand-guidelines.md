# ALPHA CODE Brand Guidelines

## 1. Brand Personality

ALPHA CODE is **minimal, technical, confident, timeless, international, and
engineering-oriented**. Its visual identity deliberately avoids generic AI
tropes—no neural meshes, brain icons, neon glows, or circuit clutter.

## 2. The Emblem — Split-Apex Monolith

The standalone mark consists of three mathematically aligned primitives on a
`1:2` architectural slope:

1. **Two mirrored monolith wings** separated by a disciplined central channel,
   representing parallel multi-agent coordination converging on verified output.
2. **A truncated flat crown** rather than a needle point, preserving optical
   sharpness at small icon and favicon sizes.
3. **A suspended keystone datum bar**, anchoring the inner counter with clean
   negative space in brushed champagne gold (or solid monochrome).

The mark functions independently of the wordmark for app icons, favicons,
terminal headers, and hardware/merchandise embossing.

## 3. Asset Inventory

| File | Purpose | Surface |
| --- | --- | --- |
| `logo-primary.svg` | Horizontal lockup with `AUTONOMOUS ENGINEERING` descriptor | Light surfaces (docs, press, decks) |
| `logo-light.svg` | Clean horizontal lockup (`ALPHA CODE` only) | Light backgrounds (`#FFFFFF`, `#F5F2EB`) |
| `logo-dark.svg` | Clean horizontal lockup (`ALPHA CODE` only) | Dark backgrounds (`#0B0C0E`, GitHub dark mode) |
| `logo-icon.svg` | Standalone rounded-square app emblem | GitHub avatar, desktop launcher, docs |
| `logo-monochrome.svg` | Pure single-color (`#000000`) mark | Print, engraving, laser etching, stamps |
| `favicon.svg` | Optically thickened `32x32` icon | Browser tabs (`16px`–`32px`) |

*(Legacy `alpha-mark.svg` and `alpha-mark-dark.svg` are retained temporarily
for backward reference; prefer the new asset set above for all new surfaces.)*

## 4. Color Palette

| Token | Hex | RGB | Role |
| --- | --- | --- | --- |
| Obsidian | `#0B0C0E` | `11, 12, 14` | Primary dark surface, light-mode ink |
| Ivory | `#F5F2EB` | `245, 242, 235` | Primary dark-mode ink, light emblem base |
| Silver | `#A3AAB5` | `163, 170, 181` | Hairline rules, light-surface dividers |
| Slate Silver | `#6E747E` | `110, 116, 126` | Dark-surface dividers, secondary labels |
| Muted Charcoal | `#5A616C` | `90, 97, 108` | Light-surface descriptor text (WCAG AA contrast >= `5.5:1` on white) |
| Champagne Gold | `#C2A878` | `194, 168, 120` | Optional metallic accent on dark surfaces |
| Antique Bronze | `#9E8250` | `158, 130, 80` | Deeper accent tuned for light surfaces |

## 5. Typography

- **Wordmark:** Geometric uppercase sans-serif (`Inter`, `SF Pro Display`,
  `Segoe UI`, `Helvetica Neue`, `Arial`), weight `600`, tracked `0.22em–0.26em`.
- **Secondary Descriptor:** Weight `500`, uppercase, tracked `0.33em`.
- **Code / Terminal:** Monospace (`JetBrains Mono`, `Cascadia Code`, `SF Mono`).

## 6. Clear Space & Minimum Sizes

- **Clear space:** Maintain a minimum buffer equal to `0.5 ×` the emblem height
  on all sides of the mark or lockup.
- **Minimum digital sizes:**
  - `favicon.svg` / icon mark: `16px × 16px`
  - `logo-icon.svg`: `32px × 32px`
  - Horizontal lockups (`logo-primary.svg`, `logo-light.svg`, `logo-dark.svg`): `140px` wide (hide descriptor below `240px` wide — use `logo-light.svg` / `logo-dark.svg`).

## 7. Usage Guidelines

**Do:**
- Pair `logo-dark.svg` and `logo-light.svg` with `<picture>` and `prefers-color-scheme` on GitHub and web pages.
- Use `logo-monochrome.svg` where single-color reproduction is required.
- Preserve exact vector proportions and the `1:2` slope.

**Don't:**
- Stretch, skew, rotate, outline, or add drop shadows/glows to the emblem.
- Swap the champagne-gold accent for saturated neon cyan, purple, or rainbow gradients.
- Place `logo-dark.svg` on light surfaces or `logo-light.svg` on dark surfaces.
- Combine the mark with unrelated third-party logos in a way that implies endorsement.

## 8. Trademark & Licensing Note

These vector assets are original works created for ALPHA CODE. Under Apache
License 2.0 Section 6, the software license does not grant trademark rights to
use the ALPHA CODE name or logo for confusingly similar third-party branding.
