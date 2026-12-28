"""How saarthi's design is drawn and checked: `nix run .#design -- <step>`, from anywhere in the repository.

Each step writes to design/out, which git ignores, and fails when what it checks does not hold."""

import argparse
import sys

STEPS = {
    "derive": "work the four themes out from their recipe and compare them with design/tokens.json (--write to change it)",
    "align": "every screen against its guides, by where Chrome put things",
    "contrast": "every word and icon against the pixels under it",
    "calm": "the chroma of the ground and of the page, on the three nights, or of the pictures named",
    "admin": "the hub's admin page as it is, with invented answers, in design/out/admin.html",
    "built": "the hub's page as built, with every badge and every state of its buttons, in design/gallery-hub2",
    "badges": "how much of its tile each object on a seal takes, the clients' held to the animals'",
    "opens": "what the hub's tables move when a row opens, asks and closes: nothing sideways, and nothing above it",
    "forms": "the forms that share an account and give a quota: every field changed, sent and closed, and no script fails",
    "frame": "the hub's page scrolled under its borders at five sizes, and what is empty at a phone's left",
    "page": "contrast, calm and width of the web pages named, files or URLs, in each theme at 1440, 1024 and 412",
    "web": "the shapes and fonts in design/web, for the hub's page, against what is drawn (--write to change them)",
    "views": "the four states in grey and as two kinds of colour-blind eyes see them",
    "tui": "the terminal's screens as files, and as kitty draws them",
    "paths": "every drawn shape's path, for the app, the web and icon files, in design/out/shapes.json",
    "app": "the app's icon, its sign in the status bar and the logo its boot log begins with, into android/app",
    "pictures": "the pictures of docs/design",
    "steps": "the page after the first build on the phone: a session's left side, its steps, its edge",
    "rest": "the page of the screens no round had drawn: history, notebooks, statistics, settings, a shell",
    "tabs": "the page of the chosen tab, three ways",
    "talk": "the page after the third build in the hand: a conversation's frame, steps, a turn's line, the ways through it",
    "gallery": "the page of round 7, with what the steps before it found",
    "check": "derive, web, badges, align, contrast, calm, opens, forms and frame",
    "all": "check, views, tui, paths and gallery",
}


def step(name, args):
    if name == "derive":
        import derive

        return derive.run(args.write)
    if name == "web":
        import web

        return web.run(args.write)
    if name == "views":
        import theme
        import views

        return views.run(theme.DUSK)
    module = __import__({"align": "check_align"}.get(name, name))
    return module.run(args.pictures) if name in ("calm", "page") else module.run()


def main():
    listed = "\n".join(f"  {name:10}{what}" for name, what in STEPS.items())
    parser = argparse.ArgumentParser(
        prog="design", description=__doc__, epilog=f"steps:\n{listed}", formatter_class=argparse.RawDescriptionHelpFormatter
    )
    parser.add_argument("step", choices=STEPS, metavar="step")
    parser.add_argument("pictures", nargs="*", help="for calm: pictures to measure; for page: pages")
    parser.add_argument("--write", action="store_true", help="for derive: write the colours into design/tokens.json; for web: the files into design/web")
    args = parser.parse_args()
    check = ("derive", "web", "badges", "align", "contrast", "calm", "opens", "forms", "frame")
    steps = {"check": check, "all": (*check, "views", "tui", "paths", "gallery")}.get(args.step, (args.step,))
    failed = [name for name in steps if step(name, args)]
    if failed:
        print(f"failed: {', '.join(failed)}")
    return bool(failed)


sys.exit(main())
