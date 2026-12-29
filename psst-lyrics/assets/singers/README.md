# The two singers

Dynamic Lyrics puts Hatsune Miku or Kasane Teto on stage for the songs they sing. The figures are
the work of others, who let everybody use them as long as they are named:

| Files | Model | By | Licence |
| --- | --- | --- | --- |
| `miku.bin`, `miku.webp` | [Hatsune Miku - Idle Animation](https://sketchfab.com/3d-models/hatsune-miku-idle-animation-b06131c534314462b43005a404c6e84b) | [fatymazali](https://sketchfab.com/fatymazali) | [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/) |
| `teto.bin`, `teto.webp` | [Kasane Teto](https://sketchfab.com/3d-models/kasane-teto-c29fb90fb1dc49ca8bd750efe569be4b) | xunbile | [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/) |
| `miku.moves`, `teto.moves` | [AIST++](https://google.github.io/aistplusplus_dataset/), the moves of real dancers | Google LLC | [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/) |

**What was changed.** Their design is as their makers had it. `make.py` turned the downloads into
what a small program can draw: one mesh and one sheet of paint each, coarser cuts for when they are
far away, joints for hair, skirts, tie and fingers that had none, and for Miku the shapes that open
her mouth and shut her eyes, which were modelled but could not move. Under her skirt she wears plain
dark shorts.

**The dances.** AIST++ has the moves of street and jazz dancers in three dimensions, worked out from
the videos of the AIST Dance Video Database (the videos themselves are not used here). The scripts in
`dances` took thirty-four stretches of 16 beats in which nothing went wrong with the tracking and
nobody goes to the floor, then fitted them to the two figures: weight and steps as danced, lengths
as modelled, feet that stand where they stand, and arms and legs out of the body, the hair, the
clothes and each other. They are changed for a stage as well. Time is bent inside every beat, so
that a move arrives on it and stops there, and the last picture of a phrase is held; somebody who
stood sideways half faces the audience; steps are no wider and no deeper than suits the figures; and
no hand stays before the face or the skirt. In thirteen of them the arms are our own, set beat by
beat in `plan.py` over the recorded steps, and most of the others end on a picture set there. Hair,
skirts, tie and straps hang through all of it by a simulation that runs once, there; the app plays
back what it came to.

What each dance shows and when is said in the head of the `.moves` files, for whoever picks one:
`kind` (`big`, `groove`, `fast` for quick songs danced at half their beat, `quiet`), `lively`,
`cues` (the beats on which a hand goes up, points, reaches out and so on), `face` (for each half beat
whether her face is free and looks ahead), `opens` (how good its first beat is to begin on) and
`pose`, the beat of the picture it is remembered by. `dances/tell.py` works them out.

- R. Li, S. Yang, D. A. Ross, A. Kanazawa, *AI Choreographer: Music Conditioned 3D Dance Generation
  with AIST++*, ICCV 2021.
- S. Tsuchida, S. Fukayama, M. Hamasaki, M. Goto, *AIST Dance Video Database: Multi-genre,
  Multi-dancer, and Multi-camera Database for Dance Information Processing*, ISMIR 2019.

## The characters

The two characters belong to others again, and their owners let people use them under terms that the
licence above does not replace:

- **Hatsune Miku.** This app features an adaptation of Hatsune Miku, © Crypton Future Media, Inc.
  2007, licensed under a [CC BY-NC](https://creativecommons.org/licenses/by-nc/3.0/).
  See [Crypton's guidelines](https://piapro.net/intl/en_for_creators.html).
- **Kasane Teto.** Drawn by 線, voiced by 小山乃舞世, looked after by ツインドリル (TWINDRILL).
  See [the guidelines for the character](https://kasaneteto.jp/guidelines/character.html).

Which means for whoever passes this on or changes it:

- not for money: neither the app with them in it nor the figures by themselves;
- keep the names above with it;
- nothing violent or sexual with them. The app itself keeps them off stage for such songs.

## Making the files again

    python3 make.py hatsune_miku_-_idle_animation.glb 重音.glb

with the two downloads, Python 3, numpy, scipy, pillow and meshoptimizer. What the files hold is
said in `src/space/dolls.rs` and `src/kinetic/show/singers/model.rs`. The dances after that, with
[the motion data](https://github.com/google/aistplusplus_dataset/releases/download/v1.0/motions.zip)
of AIST++ (about a quarter of an hour on four cores):

    python3 dances/bake.py motions.zip
