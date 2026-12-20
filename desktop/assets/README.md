# Transio app icon

The 1024 px master is `Transio.png`. To export each transparent PNG for packaging, use `sips -z SIZE SIZE Transio.png --out Transio-SIZE.png`. The app, Windows and Linux trays, and Windows executable embed these sizes. The packaging script also generates the macOS ICNS and Windows ICO.

The macOS menu bar uses a separate monochrome mark. Export the 36 × 36 template with `sips -s format png TransioTemplate.svg --out TransioTemplate.png`. AppKit draws it at 18 points and chooses the color from the menu bar appearance.

The built-in imagegen tool produced the icon in edit mode, with transparency enabled. The two prompts were

> Simplify this Transio app icon into an exceptionally minimal flat two-colour design. Keep its blue rounded square silhouette, front view and transparent margins, and the identity of the large white T. Completely remove the turquoise ribbon, arrows, folds, shadows, gloss and all dimensional effects. One pure white solid geometric T with rounded terminals, its centered stem ending in just a small diagonal lower-left taper suggesting speech. Perfect symmetry across the top. The T is one single seamless confident shape, with no other marks, no outline or layers. Use generous calm padding around the T. A clean vivid cobalt-blue tile with at most a very gentle same-blue tonal shift, no highlights. Crisp flat vector-like precision, legible at 16px. Single centered square macOS app icon on a square 1024×1024 canvas, outer 7% of canvas TRANSPARENT on all four sides, nothing outside tile, no mockup or lettering other than T.

> Edit this square Transio app icon. Remove the dark smudge / transparent hole on the lower left blue area beside the T, and produce an immaculate final flat vector-like icon. Preserve the white T with rounded ends and its elegant little tapered speech-tail, its scale and placement. Preserve the rounded square, same shape and position. The entire interior of the tile must be fully opaque, an utterly clean, even, flat azure-blue solid fill #1262ED edge to edge behind the white T, exactly two solid colors and absolutely no shadows, no gradients, highlights, blemishes, grain, textures or other objects. Outside the rounded blue square leave real transparency and clean equal margins. Visually precise, optically centered flat mark. Single 1024x1024 icon.

## Control icons

The query window, capture toolbar, and preferences use the same artwork on all platforms. Each
24-unit cell of `controls/symbols.svg` corresponds to a `Symbol` in
`src/view/icons.rs`, ordered left to right and then top to bottom. Export the
SVG at its declared 576 × 768 size with a transparent background to
`controls/symbols.png`. The app uses the alpha channel and applies the light
or dark tint once per icon.

## Service icons

The app bundles these PNG files unchanged for offline use. Each mark belongs to its respective owner.

- [Xiaomi MiMo](https://mimo.mi.com/) uses the [official site icon](https://mimo.mi.com/favicon.png) in both appearances.
- [Qwen](https://www.qianwen.com/) provides separate [light appearance](https://img.alicdn.com/imgextra/i2/O1CN01taBbMS1CfyJoOt0lB_!!6000000000109-2-tps-80-80.png) and [dark appearance](https://img.alicdn.com/imgextra/i4/O1CN01PIhuaD29Z9kq4Y1xq_!!6000000008081-2-tps-80-80.png) icons.
