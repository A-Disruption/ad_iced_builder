# Building applications in ad_iced_builder

A project is one text file, `name.adui`, in YAML. It becomes a desktop application in Rust with iced. You write the file; the builder shows it at once if it is open there, and the person can go on with it by hand. There is nothing to compile while you work.

`PROGRAM` below stands for this program:
    {program}

## How to work

1. Work in the project the person has open, or the one they named. Make a new file only if they ask for one: they see nothing of a file that is not open in the builder.
2. Build in small steps, because the person is watching. Every step is one change to the file that leaves a project without mistakes, and shows something new:
   1. the page with its frame: the container with `role: page`, the title, and a menu if there is one
   2. each section by itself, from top to bottom, with its state and with sample content where it would be empty
   3. the flows, one or a few that belong together at a time
   4. the looks, and what is left to put right

   A new page of some size takes four to ten steps; a small change takes one. Change only the part of the file that a step is about, rather than write the whole file again. Refer to a page, a field or a type only once it is there. Say in a few words what each step is before you make it.
3. `PROGRAM check shop.adui` says what is wrong, with line numbers. Do this after every step, and put it right before the next. `hint` lines do not stop anything, but are usually right.
4. `PROGRAM press shop.adui title="No light" add` uses the application and says what changed in the state and what was saved (more below). This is how you find out that a flow does what it should. Try what should fail as well.
5. `PROGRAM picture shop.adui page.png title="No light" add` draws it. Look at the picture: it shows what `check` cannot, such as text that does not fit or a gap that looks wrong.
6. `PROGRAM describe pick_list` says everything about a kind of widget; `describe shop.adui` lists what is in a project, with the state each page has. Look things up rather than guess: there are many settings. Look up all you need for a step at once, as in `describe slider radio pick_list`.

Never touch `name.test.db`, the person's own test data. `press` and `picture` do not use it.

## An example

```yaml
{example}```

## A larger example

It has a table, a page for one row with a copy of it, a part that changes with the state, and a question before something is deleted.

```yaml
{books}```

- **Show something only sometimes:** a text can come out empty, as in the title of the first page. For anything else make small pages, put a `view_reference` with `more_pages` where they go, and switch it, as `Show lending` does. The small pages have state of their own, so `set` what they show.
- **Ask first:** a `layer` is there while its state `name_open` is true.
- **A table that filters:** `rows_from` is any Rust that makes a list. `=event.row` is the row that was pressed; `=event.index` counts in what is shown, so find the row by its key. Clear `name_selected_rows` when you leave the page, so that the same row can be pressed again.
- An `Option` is set with `=Some(…)` or `=None`. Today is `chrono::Local::now().date_naive()`, and `.format("%-d %B %Y")` writes a day out.

## An example with a menu

It has a menu beside its pages, a choice from the rows of another list, a day, and a table with columns that are calculated.

```yaml
{hours}```

- **The page that is open stands out in the menu:** `active_style_name` is the style while `style_condition_field` is true, or is equal to `style_condition_value`. A `view_reference` named `shown` keeps its page in `shown_selection`, of a type `ShownSelection` with a variant for each page.
- **A day:** a `date_picker` named `day` keeps it in `day_selection`. `self.day_selection.date()` is an `Option<NaiveDate>`. Nothing is chosen at first; `Begin` shows how to start with today.
- **A choice from the rows of a list:** `rows_of: Client` offers the rows of the kept list, wherever that is. `name_selected` is an `Option<String>` with the key of the row as text. What is shown is the field `name`, or another one with `shown:` beside the `key` of the type. There is no choice for all of them; put a button beside it that clears `name_selected`.
- **`Link<Client>`** is the key of a client, an i64 or a Uuid, and a table shows the name for it. It stays when that client is deleted, and then has no name.
- **Calculated columns:** make a type without a `key` for what a row shows, and fill it in `rows_from`. Rust that begins with `{` goes in parentheses. The rows come from the state of this page, so put the list on the page that has the table, and copy what it needs from other lists when a row is made, as `Add entry` does with the rate.
- **Numbers written out:** `{format!("{:.2}", self.total)}`; a text cannot have `{self.total:.2}`.

## The file

- Names of types, pages, flows and state are the keys. Order matters for fields, variants, columns and children, and for nothing else.
- A page is `state:` and `layout:`. The layout is one widget. One page has `main: true`; it is the one that opens.
- A widget is written as its kind with its text, and its settings beside that, at the same depth: `- button: Save`, then `name: save` under `button`. A kind without a text is `- column:`.
- **Give a widget a `name`** if a flow listens to it. Its name is written `add item` or `add_item`; in `when:` it is always `add_item`.
- **Widgets make state by themselves.** A `text_input` named `title` keeps its text in `title_value`; the list of widgets below says which state each kind makes. Do not declare it, just use it. Declare the rest under `state:`.
- `state:` takes a type, or `{ type: i64, starts: "5" }` where `starts` is Rust. `kept: true` on a `Vec` of a type with a `key` saves its rows in the application's database: they are loaded at the start and every change is saved, with nothing more to do. Other pages can use it as `Main/tickets`.
- A `key` is a field of type i64 or Uuid. New rows get theirs by themselves; do not set it in `make`.
- Text with `{…}` holds Rust: `"{self.note}"`, `"{self.tickets.len()} open"`. State of the same page is always `self.name` in Rust. Put such text in quotes, as YAML gives braces a meaning of their own.
- Quote anything YAML would read differently: text with `: ` or ` #` in it, and text that is a number, `yes`, `null` or begins with one of `{ [ & * ! | > ' " % @`.
- A `pick_list` with `choices_from: Level` holds an `Option<Level>` in `name_selected`. To put it in a field of type Level: `=self.level_selected.clone().unwrap_or_default()`.
- With `options: [Small, Large]` it holds an `Option<String>`. Use that where the words have to read well: a variant is one word of letters, digits and `_`, and is shown the way it is written.
- Comments you write are lost when the person saves in the builder.
- **Leave the part `builder:` at the end alone.** The builder makes it; a new file has none. When you rename a type, a field, a variant, a page or a flow, write `was: old name` in it, so the builder knows it is the same one and the rows in the database stay. A plain field becomes `new_name: { type: String, was: old_name }`.
- A list of rows to start with is something the person makes in the builder. Do not write `name.rows.json`.

{types}
## Trying it out

{press}
## Looks

A project is drawn in one of two design systems. `design: Moonveil` at the top of the file chooses it; without that line it is Iced. Each has styles of its own by name, so look up those of the one you use.

Leave the rest to the design. Put `role: page` on a container around everything, `role: card` on a container around what belongs together, `lead: true` on the title and on the main button. The widgets inside follow, except on a page inside a `view_reference`, which needs a container with a role of its own. They stay right when the person changes the design. Set sizes and styles by hand only where that is not enough, and then with the steps of the design, as in `spacing: MD`.

A `column` or `row` is as large as what is in it, unless it has `width: fill` or `height: fill`. What should fill the window has to say so all the way down.

{design}
## Pages

- `go to: Help` shows another page in place of this one.
- To keep something around the pages, such as a menu, write `- view_reference: Orders` in the main page, with `name: shown` and `more_pages: [Customers, Help]`. Then `- go to: Help` with `in: shown` switches it. It works on any page; from another one say `in: Orders/shown`.
- A flow about a page that is not the main one says so, as in `page: Help`, and `self` is that page. That is so for the flows of its widgets, and for any others whose Rust uses its `self`. A flow without `page` is about the main page. State of another page is `Help/note`, alone or as `=Help/note`. Rust sees only `self`, the page of the flow, so to calculate with something from another page, `set` it to a field of this one first, or go through a list with `for each: Clients/clients`.

- **What several pages need** is kept in the state of one of them, mostly the main page, and the others reach it from their flows as above. A flow that changes page can also `set` what the next one shows.

## The window

```yaml
window:
  width: 1100
  height: 700
  use_native_frame: true
  title_bar: Top bar
```

`use_native_frame: true` has the application draw its own title bar, with the title and the buttons to minimize, maximize and close. `title_bar` names a page that goes between them, such as a `row` with a menu or a search field; make it as any other page, and leave out the title and those buttons. Without `use_native_frame` the page is not shown. `picture` draws the pages and not the title bar.

## Flows

{steps}
Rust in a flow is real Rust and is checked as such. `self` is borrowed, so `.clone()` what you take out of it. A field alone, as in `=order.customer`, needs no `self` and no `clone`.

## Widgets

{widgets}
