# AntiWebUI

A lightweight framework for building UIs in **Rust with its own wgpu renderer**, no WebView required.

- **Fractional scaling done right from the start**: styles are written in logical pixels and layout happens in integer physical pixels. Borders stay crisp at 125% or 180%, and elements with the same style have the same size wherever they are placed.
- **Browser-grade text selection**: drag selection across multiple elements, double/triple click, copy, and the primary selection.
- **IME support**: Wayland text-input-v3, XIM on X11, `NSTextInputClient` on macOS, and IMM32 on Windows. Preedit text is shown inline.
- **SolidJS-like**: builders such as `div().flex().gap(8.0)` and fine-grained updates driven by `signal()`.

## showcase

 - Wayland shell ([shoji-bar-4](https://github.com/bea4dev/shoji-bar-4))
![](./image/wayland.png)

 - PDF viewer (`cargo run --example pdf --features=pdf -- filepath`)
![](./image/pdf.png)

 - Markdown editor (`cargo run --example markdown_editor --features=markdown -- filepath --split`)
![](./image/markdown.png)

 - Latex support (included in Markdown)
![](./image/latex.png)

## Example

```rust
use anti_webui::prelude::*;

fn main() {
    App::new().title("Counter").run(|| {
        let count = signal(0);
        div()
            .flex().flex_col().gap(8.0).p(16.0)
            .child(text(move || format!("Count: {}", count.get())))
            .child(button("+1").on_click(move |_| count.update(|c| *c += 1)))
    }).unwrap();
}
```

```sh
cargo run -p anti-webui --example showcase
cargo run -p anti-webui --example widgets
# During development, dynamic linking speeds up builds, just like in Bevy
cargo run -p anti-webui --example showcase --features dynamic_linking
```


## Common mistakes

### Working out positions in logical pixels

Every length is rounded to whole physical pixels on its own, *before* layout. A position you work out from other lengths is rounded apart from them, so it can end up 1–2 physical pixels off at scales such as 125% or 150%, though it looks right at 100%.

Take a 10 px dot in a 20 px ring with a 2 px border:

```rust
let ring = || div().relative().size(20.0).border(2.0).rounded(10.0);
let dot = || div().absolute().size(10.0).rounded(5.0);

// Wrong: (20 - 2 * 2 - 10) / 2 = 3. At 150%, 3 becomes 4.5 and then 5,
// which leaves 5 px on the left and 4 px on the right.
ring().child(dot().left(3.0).top(3.0));

// Right: layout finds the middle, in physical pixels.
ring().child(dot().inset(0.0).m(AUTO));
```

| For | Don't write | Write |
|---|---|---|
| The middle | `.top((H - size) / 2.0)` | `.top(0.0).bottom(0.0).my(AUTO)` on an `absolute()` element |
| All that is left | `.w(W - 2.0 * (BORDER + PAD))` | `.w(pct(100.0))` or `.flex_1()` |

`items_center()` and `justify_center()` are fine for most things, but when the space left over is odd they are half a physical pixel off. For small shapes where that shows, such as a dot in a ring, use `m(AUTO)`: it makes the element 1 px smaller instead, so it is always exactly in the middle.

It is worth checking your UI at 125%, 150% and 175%. The details are in [01-pixel-model](docs/design/01-pixel-model.md) (R8, in Japanese).

## Crates

| Crate | Role |
|---|---|
| `anti-webui` | Facade (`dynamic_linking` feature) |
| `anti-webui-core` | Reactivity, node tree, style resolution, layout, text, selection, editing, input handling |
| `anti-webui-style` | Style types and the `Styled` builder trait |
| `anti-webui-widgets` | Standard widgets such as buttons, inputs, menus, dialogs and tables, plus theming |
| `anti-webui-wgpu` | Renderer |
| `anti-webui-video` | Video decoding and audio. Uses FFmpeg loaded at runtime and contains no FFmpeg code (`video` feature) |
| `anti-webui-wayland` | Wayland backend |
| `anti-webui-x11` | X11 backend |
| `anti-webui-macos` | macOS backend (AppKit) |
| `anti-webui-windows` | Windows backend (Win32) |
| `anti-webui-app` | Wires the above together; offscreen rendering |


## License

Licensed under either the MIT License or the Apache License 2.0, at your option ([LICENSE-MIT](LICENSE-MIT), [LICENSE-APACHE](LICENSE-APACHE)). Authored by bea4dev.

`anti-webui-symbols-outlined` is Apache License 2.0 only, to match the font it bundles. Video only loads FFmpeg at runtime and contains no FFmpeg code ([24-video](docs/design/24-video.md)).
