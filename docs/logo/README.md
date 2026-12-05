# Bails' logo

A cricket club's crest: the wicket, three stumps with the two bails resting on them, on an orange shield (#101). Bails
rests on Wicket's ideas the way the bails rest on the stumps; the shield also stands for the safety Rust is known for.

## Files

| File | What it is |
| --- | --- |
| `bails-icon.svg` | The icon, on a grid of 64 × 64, for light and dark backgrounds alike. |
| `bails-icon-16.svg` | The icon drawn pixel by pixel for 16 px, where the other one blurs. |
| `bails-horizontal.svg`, `bails-horizontal-dark.svg` | The icon with the word beside it, for light and dark backgrounds. |
| `bails-vertical.svg`, `bails-vertical-dark.svg` | The icon with the word below it, for light and dark backgrounds. |
| `*-ink.svg`, `*-white.svg` | Each of them in one colour, ink or white; the wicket is cut out of the shield. |
| `favicon-16.png`, `favicon-32.png` | The favicon of the browsers' tabs; the 16 px one from `bails-icon-16.svg`. |
| `apple-touch-icon.png` | 180 px, on white, for Apple's home screens, which fill what is transparent with black. |
| `icon-512.png` | 512 px, for everything else. |

The examples serve the favicon through [`examples/favicon`](../../examples/favicon/).

## Colours

| Name | Value | Where |
| --- | --- | --- |
| Bails orange | `#F27F1B` | The shield: in the family of Wicket's orange, a little deeper, towards rust. |
| White | `#FFFFFF` | The wicket. |
| Ink | `#231F1C` | The word on light backgrounds, and the one-colour logo. |
| Snow | `#F4EFEA` | The word on dark backgrounds. |

## The word

"Bails" is set in Roboto Slab Bold (Apache License 2.0), with its kerning, and turned into outlines, so the files need
no font. Its capitals are 56 % as high as the icon beside it, and 36 % as high as the icon above it.

## Changing it

The shapes are plain paths on the icon's grid of 64 × 64: the shield, `M10,4H54Q58,4 58,8V27C58,45 47,55 32,61C17,55 6,45
6,27V8Q6,4 10,4Z`; the bails, rounded bars from 14 to 30 and from 34 to 50, 12 to 18 high; the stumps, 8 wide at 16, 28
and 40, 22 to 46 high. Every edge is on an even number, so the icon is sharp at 32 px. Nothing is taken from Wicket's
logo, which belongs to the Apache Software Foundation, or from any other project's.
