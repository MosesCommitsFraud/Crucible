# Licences

Fonts, signs, colours and pictures that come with Crucible and whose licences ask to be passed on with it, and where the pictures are from. At the end stands what dictation is built on. What else Crucible is based on is in `THIRD_PARTY_NOTICES.md`.

## Pierre theme

The colours for code and changes in `ui/theme/src/palette.rs` are based on [`@pierre/theme`](https://github.com/pierrecomputer/pierre) 2.1.0 under the [Apache License 2.0](ui/theme/assets/licenses/Apache-2.0.txt). Some of them are darker or lighter here for contrast. Its notice:

> This theme was built on top of [GitHub's Visual Studio Code Theme](https://github.com/primer/github-vscode-theme), reusing its technique and build tooling, which we have since iterated on for more specific language tokens.

```text
MIT License

Copyright (c) 2020 Primer

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.
```

## Pierre diffs

The signs for lines left out in `ui/theme/src/pierre.rs` come from [`@pierre/diffs`](https://github.com/pierrecomputer/pierre) 1.7.0-beta.4, Copyright 2025 Pierre Computer Company, under the [Apache License 2.0](ui/theme/assets/licenses/Apache-2.0.txt). How the colours of changes are mixed in `ui/theme/src/shades.rs` and how their rows are laid out in `ui/features/diff` follow its stylesheet.

## Pierre trees

The signs for kinds of files in `ui/theme/src/filetypes.rs`, and which file gets which, come from [`@pierre/trees`](https://github.com/pierrecomputer/pierre) 1.0.0, Copyright 2025 Pierre Computer Company, under the [Apache License 2.0](ui/theme/assets/licenses/Apache-2.0.txt), with the additions of T3 Code in `packages/shared/src/fileTreeIcons.ts` at commit `21ade2d3701`. Among those are icons of Lucide, of Pierre VS Code Icons 0.0.10 under the MIT License and of [Simple Icons](https://github.com/simple-icons/simple-icons) under CC0. The shapes are unchanged, only their colours are set by Crucible. Logos of languages and tools are trademarks of their owners and only say which kind of file is meant.

## Icons of refurnish

The icons in `ui/theme/src/refurnish.rs` come from `apps/web/src/classicIcons.tsx` of [refurnish](https://github.com/maria-rcks/refurnish) at commit `f5a2881cfb5`. Those under `drawn!` it draws itself:

```text
MIT License

Copyright (c) 2026 T3 Tools Inc.
Copyright (c) 2026 maria-rcks

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.
```

Those under `pierre!` are the beta icons of [`@pierre/icons`](https://github.com/pierrecomputer/pierre) 2.0.0-beta.6, Copyright 2026 Pierre Computer Company, under the [Apache License 2.0](ui/theme/assets/licenses/Apache-2.0.txt). Some are turned, otherwise their shapes are unchanged.

## Fonts

OpenMono is included as published, Inter in the files that Rune comes with. Both are under the SIL Open Font License 1.1.

| Font | Version | Copyright | License |
|---|---|---|---|
| Inter | 4.001 | © 2016 The Inter Project Authors (https://github.com/rsms/inter) | [OFL 1.1](ui/theme/assets/fonts/Inter-OFL.txt) |
| OpenMono | 1.002 | © 2015-2026 Renzhi Li, © 2025 Ahmed Hatem, © 2026 Anomaly | [OFL 1.1](ui/theme/assets/fonts/OpenMono-OFL.txt) |

Rune brings another as a fallback, under the same license:

| Font | Copyright |
|---|---|
| IBM Plex Mono | © 2017 IBM Corp. with Reserved Font Name "Plex" |
| KaTeX, 20 faces for formulas | © 2009-2010 Design Science, Inc., © 2014-2018 Khan Academy, with Reserved Font Names "KaTeX_*" |

## Formulas

What draws formulas comes with Rune as a module that runs in a sandbox. It holds [RaTeX](https://github.com/erweixin/RaTeX) 0.1.16 under the MIT License and `unicode-normalization` 0.1.26 under the MIT License or Apache License 2.0, and the Unicode License v3.

## Cloudbreaker

The two themes of that name come from [Cloudbreaker](https://github.com/Haaris-7/Cloudbreaker) at commit `bdb888136173f90d7084ef5f7fcf15a57aea96a9`: their colours in `ui/theme/src/builtin.rs`, how the parts of the window lie on the picture in `ui/theme/src/scene.rs`, which the other themes with a picture share, and the picture `ui/theme/assets/scenes/cloudbreaker.png`. The picture is `themes/cloudbreaker-evening.png` with one point for each of its blocks of five by five, which loses nothing. The repository does not say which photograph it was made from.

```text
MIT License

Copyright (c) 2026 Haaris-7

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.
```

## Pictures of the themes

The other pictures in `ui/theme/assets/scenes` are drawn by `tools/scenes.py` from these photographs, in few colours and coarse points like the one of Cloudbreaker. All of them are in the public domain or given to it with [CC0 1.0](https://creativecommons.org/publicdomain/zero/1.0/). NASA, ESA, CSA and STScI do not endorse Crucible.

| Picture | Photograph | By | Licence |
| --- | --- | --- | --- |
| `alpenglow.png` | [Matterhorn sunset 2016 (Unsplash)](https://commons.wikimedia.org/wiki/File:Matterhorn_sunset_2016_%28Unsplash%29.jpg) | Sam Ferrara | CC0 1.0 |
| `ember.png` | [Sunset in the mountains (Unsplash)](https://commons.wikimedia.org/wiki/File:Sunset_in_the_mountains_%28Unsplash%29.jpg) | Sergey Pesterev | CC0 1.0 |
| `rose.png` | [Altmünster - Pink mountain sunset](https://commons.wikimedia.org/wiki/File:Altm%C3%BCnster_-_Pink_mountain_sunset.jpg) | simon | CC0 1.0 |
| `iris.png` | [Mountain Sunset (Unsplash)](https://commons.wikimedia.org/wiki/File:Mountain_Sunset_%28Unsplash%29.jpg) | Andy Matthews | CC0 1.0 |
| `aurora.png` | [Northern Lights above Iceland (Unsplash)](https://commons.wikimedia.org/wiki/File:Northern_Lights_above_Iceland_%28Unsplash%29.jpg) | Vincent Guth | CC0 1.0 |
| `grove.png` | [Misty coniferous forest on a slope (Unsplash)](https://commons.wikimedia.org/wiki/File:Misty_coniferous_forest_on_a_slope_%28Unsplash%29.jpg) | Jon Flobrant | CC0 1.0 |
| `graphite.png` | [Misty morning mountain (Unsplash)](https://commons.wikimedia.org/wiki/File:Misty_morning_mountain_%28Unsplash%29.jpg) | Jesse Orrico | CC0 1.0 |
| `carina.png` | [NASA’s Webb Reveals Cosmic Cliffs, Glittering Landscape of Star Birth](https://commons.wikimedia.org/wiki/File:NASA%E2%80%99s_Webb_Reveals_Cosmic_Cliffs%2C_Glittering_Landscape_of_Star_Birth.jpg) | NASA, ESA, CSA and STScI | public domain |
| `andromeda.png` | [Andromeda Galaxy Composite](https://commons.wikimedia.org/wiki/File:Andromeda_Galaxy_Composite.jpg) | NASA/JPL-Caltech/K. Gordon (University of Arizona) | public domain |
| `keyhole.png` | [Keyhole Nebula - Hubble 1999](https://commons.wikimedia.org/wiki/File:Keyhole_Nebula_-_Hubble_1999.jpg) | NASA, The Hubble Heritage Team (AURA/STScI) | public domain |

## Logos of the agents

The logos of Claude, OpenAI, Anthropic, OpenRouter, Ollama, OpenCode, fx, Grok, Kiro, Antigravity, Pi and Meta in `ui/theme/src/icons.rs` are trademarks of their owners. Crucible shows them only to say which agent or service is meant. It belongs to none of them and is not endorsed by them. The outlines are those of [Simple Icons](https://github.com/simple-icons/simple-icons) (CC0 1.0) for Claude, OpenAI, Anthropic, OpenRouter and Ollama, and of [Lobe Icons](https://github.com/lobehub/lobe-icons) (MIT, Copyright (c) 2023 LobeHub) for OpenCode and Antigravity. The sign of 1Password in `ui/theme/src/programs.rs` is a trademark of AgileBits, is only shown for its accounts, and comes from Simple Icons. Those of fx, Grok, Kiro, Pi and Meta come from T3 Code, scaled to the size of the others. The penguin of Linux in the same file is that of Simple Icons too, and stands for a computer with Linux.

## unicode-width

The table in `blood/src/widths.blood` is made from [unicode-width](https://github.com/unicode-rs/unicode-width) 0.2.3, which is under the MIT License or Apache License 2.0.

```text
Copyright (c) 2015 The Rust Project Developers

Permission is hereby granted, free of charge, to any
person obtaining a copy of this software and associated
documentation files (the "Software"), to deal in the
Software without restriction, including without
limitation the rights to use, copy, modify, merge,
publish, distribute, sublicense, and/or sell copies of
the Software, and to permit persons to whom the Software
is furnished to do so, subject to the following
conditions:

The above copyright notice and this permission notice
shall be included in all copies or substantial portions
of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF
ANY KIND, EXPRESS OR IMPLIED, INCLUDING BUT NOT LIMITED
TO THE WARRANTIES OF MERCHANTABILITY, FITNESS FOR A
PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT
SHALL THE AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY
CLAIM, DAMAGES OR OTHER LIABILITY, WHETHER IN AN ACTION
OF CONTRACT, TORT OR OTHERWISE, ARISING FROM, OUT OF OR
IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER
DEALINGS IN THE SOFTWARE.
```

## Hex

Cutting long recordings where it is quietest, and never giving silence to the model, in `crates/voice/src/speech.rs`, follow [Hex](https://github.com/anomalyco/hex) at commit `b39767204ab35f83eedd8cc7ea58f3f65ef8c56e`. The code is new.

```text
MIT License

Copyright (c) 2026 Christopher Langton

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.
```

## transcribe.cpp

`crates/voice/src/native.rs` declares the C interface of [transcribe.cpp](https://github.com/handy-computer/transcribe.cpp) 0.6.0 after its `transcribe.h`. The engine itself does not come with Crucible. It is downloaded for dictation when somebody first uses that, and brings the licences of what is in it in its folder `licenses`.

```text
MIT License

Copyright (c) 2026 The transcribe.cpp authors

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.
```

The model that is downloaded with it, Cohere Transcribe 2 in the form of [`handy-computer/cohere-transcribe-2.0-gguf`](https://huggingface.co/handy-computer/cohere-transcribe-2.0-gguf), is under the [Apache License 2.0](ui/theme/assets/licenses/Apache-2.0.txt).
