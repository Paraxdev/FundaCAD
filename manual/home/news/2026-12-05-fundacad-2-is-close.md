---
title: FundaCAD 2 is almost here
date: 2026-12-05
summary: v2 is getting close to its first release, so here's a little peek at where it's at :D
---
quick update, FundaCAD 2 is getting close to its first release :D

v2 is a full rewrite in rust. there's no browser inside the app anymore, it's just the app, the engine and the MCP server talking to each other directly, so everything feels a lot snappier.

here's a few screenshots of where it's at right now

![A belt spool open in FundaCAD 2, with its parameters on the left and the history on the right](../img/fc2-spool.jpg)

you can now just grab a sharp edge and drag it to round it off, no menu needed. same for faces, grab one and pull

![A square edge on a wall bracket being dragged into a 7.5 mm fillet](../img/fc2-edge-fillet.jpg)

and when you pulled a face you can still decide afterwards if it should edit the original feature or stay its own press-pull, or pin the size as a parameter

![A pulled face with the little chip that lets you pin its size or change how it was applied](../img/fc2-press-pull.jpg)

rendering got a studio look with proper materials

![A capsule holder in the studio render with red car paint and an aluminium cap](../img/fc2-render.jpg)

and plugins now come from a browser right in the app. you pick what you want, see what it asks for, and nothing gets installed without you saying yes

![The Get plugins tab in Preferences with two plugins and their install buttons](../img/fc2-plugins.jpg)

it's not done yet, there's still bugs to squash and some v1 stuff left to port, but it's close. if you wanna try it early, the [experimental build](https://github.com/Paraxdev/FundaCAD/releases/tag/v2-experimental) is already up on github, and feel free to come say hi on the [discord](https://discord.gg/Hu86UjRwMD) <3
