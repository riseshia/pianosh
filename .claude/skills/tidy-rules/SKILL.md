---
name: tidy-rules
description: Find rules of arranging that can go and remove them. Use before every release, and when the code looks like patchwork or overfitted.
---

Nothing new is added during this round. The aim is rules that hold for songs they were not made with. Fewer rules, constants and lines follow from that; they are not the aim.

1. **Map.** One line for each rule between what was heard and the written notes: place, purpose in plain words, constants, origin (a textbook, people's playing, one song, a wish of the user).
2. **Switch each off alone.** In how many songs and bars do notes change, and what gets worse: judge, playability, leaps, regularity, likeness between songs, sung notes? Do this on songs that the rules were not made with. That a rule helps the songs it was made with proves nothing. But a single rule also fails on new songs by chance: find out how often before you run it (`docs/experiments.md`), and keep songs of another style apart.
3. **Shake each constant by 20 %.** Where many bars change, the rule hangs on a hair. Is its value better than its neighbours on new songs as well? If not, take the simplest.
4. **Remove** a rule if nothing measurable gets worse without it on new songs, or if it acts in at most two songs. Remove them as a group, compare the state before and after on new songs, and let a person hear both without knowing which is which. Exceptions: what keeps a score playable and the sung notes complete, and wishes of the user. List doubtful ones for a decision instead of keeping them silently.
5. Look for two ways of doing the same thing and keep one.
6. Afterwards `mise run check` and `mise run songs`, then once the songs kept apart for the end. Report lines, rules and constants before and after, and the songs whose notes changed most. Those have to be heard again.
