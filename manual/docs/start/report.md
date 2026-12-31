# Report a problem

When something goes wrong, or does not do what you expected, tell us. The report opens from any of these:

1. Help > Report a Problem…
2. the bug button at the foot of the view controls, on the right of the view;
3. Report a problem, on the Home screen or on the safe mode banner;
4. the message after a crash, when FundaCAD starts again.

## Send a report

1. Write what happened and what you expected. This is the only box you have to fill in.
2. Untick the app log if you do not want it in the report. After a crash there is a second tick for the crash report.
3. Open Preview, the full text the report holds, to read what it says.
4. Press Open GitHub issue. The browser opens the issue form with the report filled in, and the report is copied too.
5. Look it over, add a picture or your document if it helps, and submit.

If the report is too long for the link, a message says so. Paste it into the Report box of the form then. If something else took its place on the clipboard, press Copy Again on the message. Copy report puts the text on the clipboard without opening the browser.

Opening an issue needs a GitHub account, and nothing leaves your computer until you submit it.

## What a report holds

1. the version, your system and whether safe mode is on;
2. your description;
3. the last errors and warnings and the end of the app log, unless you untick the log;
4. the crash report of the last run, if there is one and it is ticked.

User names and file paths are hidden. Your document is never in the report. If the problem needs it, put the `.funda` file in a `.zip` and drag it into the issue yourself.

## Reduced rights

On Windows and Linux, the geometry engine runs with reduced rights: it can write only to FundaCAD's own folders, and on Linux it cannot reach the network. If support asks you to, start FundaCAD with the environment variable `FUNDACAD_ENGINE_SANDBOX=0` to turn this off.

## Ideas

Help > Suggest an Idea opens the Idea form on GitHub. Say what you are trying to make and what would help.
