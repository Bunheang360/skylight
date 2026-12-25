# AI tools

[← Back to the README](../README.md) · [User guide](guide.md) · [Calls](calls.md)

- [Usage](#usage)
- [Answer from the island](#answer-from-the-island)
- [Connecting](#connecting)

## Usage

The bar shows how much of the 5-hour limit each tool has used, as a percentage, or as a
ring if you turn **Show usage as numbers** off. Open it for the
weekly limit and a list of sessions. When a session finishes, a preview of its
reply appears. Hover to read it all.

## Answer from the island

- **Questions:** when a tool gives you choices, they appear as buttons. Click one, tick several
  where that is allowed, or write something else.
- **Permission:** allow or deny a command, or approve a plan. The whole text is shown, and the
  island never allows anything without your click.
- **Replies:** open a finished session, click "Reply", write, and press Enter. Esc stops writing.
  The island then shows what you wrote, with "You:" in front, while the tool works and above its answer.

The hooked tool's terminal cannot show a message that came from outside. It says "Reply from Skylight"
instead, and the tool is asked to begin its answer by quoting what you wrote.

You can always answer in the tool itself instead. Some tools show their own prompt only after the
island lets go, which it does when you switch to that window, close the island, or wait a while.

What works depends on the tool:

| | Hooked tool | Tool that keeps logs | Third tool |
|---|---|---|---|
| Usage limits | Yes | Yes | No |
| Questions | Yes | Yes | Yes |
| Permission | Yes | Yes | Commands, if you turn it on |
| Replies | For an hour | While it is open | For 20 seconds, longer once you open the reply |

The third tool does not tell when it needs permission. "Approve commands here" under "AI tools" therefore
asks before every command, even those it would run by itself. It is off until you turn it on.

The third tool counts as busy while the island waits for your reply, which is why that time is short.

## Connecting

When the island opens, it asks before connecting to any new tools it finds. **Connect** adds a few
entries to the settings of each tool on the card. First it saves a copy of each existing file beside
it, with `.before-skylight` at the end of its name. It keeps existing connections up to date.

Choose **Not now** to leave those tools off. You can turn them on one at a time under **AI tools**
in settings. If you leave the card unanswered, swipe to it on the open island or wait for the
island to ask again the next time it starts. While it waits, it can still read local logs for usage
and replies without changing the tool's settings.

The tool that keeps logs runs nothing of others until you agree: type `/hooks` in it once and trust
Skylight. Its usage and replies work without that. The hooked tool's usage appears after your next
message in a terminal.

To disconnect a tool, right-click, then "AI tools", and turn it off. That removes the entries, and
it stays off. Turning it off in `settings.txt` does the same, but turning it on there does not
connect it: only the switch does, or **Connect** when the island asks at its next start.

"Show AI usage" on the same page takes usage out of the bar.

What passes between the tools and the island stays on your computer. See [Privacy](../README.md#privacy).
