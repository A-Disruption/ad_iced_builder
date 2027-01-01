# UI Builder for iced

Build [iced](https://github.com/iced-rs/iced) applications by eye: lay out pages, describe your data, wire up what happens, and export a plain Rust project that no longer needs the builder.

The application runs next to the editor while you work on it, without compiling.

> Pre-alpha. Project files may change between versions.

## A reading list, start to finish

### Describe the data, get the pages

Draw your structs and enums. One button makes a list, a details page and a form from a struct, and one tick keeps its rows in SQLite.

![Making a Book struct and its pages](showcase/1-data.gif)

### Use it straight away

The preview is the running application: forms, pages and saved rows all work.

![Adding and editing books in the preview](showcase/2-run.gif)

### Shape the page

Add widgets to the tree, change them in the inspector, and see the iced code of each.

![Changing the title and adding a button](showcase/3-editor.gif)

### Say what happens

Flows connect an event to what it does. Here a button makes a book and adds it to the list.

![Building a flow and pressing its button](showcase/4-flows.gif)

### Change the look

Switch between iced's own look and [Moonveil](https://github.com/bradysimon/moonveil), and change the theme and its colors.

![Switching design system, theme and accent color](showcase/5-design.gif)

### Take the code

Read the generated Rust at any time, and export it as a Cargo project.

![The generated Rust project](showcase/6-code.gif)

## Run it

You need [Rust](https://rustup.rs).

```sh
git clone https://github.com/A-Disruption/ad_iced_builder
cd ad_iced_builder
cargo run
```
