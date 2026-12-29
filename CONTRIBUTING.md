# Helping with JustSearch

**What helps most: try it on your own files and tell me what it didn't find.** Press **Feedback** in the
window, or open an [issue](https://github.com/justsearch-app/justsearch/issues). Issues are public, so describe
the file or make up a similar one, and leave private things out. Please
[report a security weakness privately](SECURITY.md).

## How JustSearch is made

I decide what gets built, and AI agents write most of the code. The daily work happens outside GitHub, and each
version arrives here as one large change. So the code here can be behind, and what you want to repair may already
be done.

## If you want to change the code

1. **Ask first**, in an issue. Small repairs have the best chance.
2. [Build it](docs/building-and-checks.md) and run the tests. They need no network and no other files:
   `cargo test --offline --locked` and `cargo test --offline --locked -p jsr --features letter --bin letter`.
   The few that fail on some computers [stand there too](docs/building-and-checks.md#checks).
3. Add a test that fails without your change. Use invented files only.
4. Open a pull request. If it fits, I take it into my working copy, check it there, and it comes out with the next
   version, with your name on it.

Before your first change goes in, I ask you to agree to a [contributor agreement](CLA.md). You keep your rights, and I
can still offer JustSearch under another licence later.

I maintain this alone, so an answer can take a while.
