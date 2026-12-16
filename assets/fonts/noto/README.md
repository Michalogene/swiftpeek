# Noto Sans Arabic and Noto Sans Hebrew (subsets)

Fallback faces for right-to-left text (Stage 13b, ADR-0021): Inter has neither Arabic nor
Hebrew. Both fonts are by the Noto Project Authors, licensed under the SIL Open Font License
1.1 (`LICENSE.txt`, identical for both families).

Source: `github.com/google/fonts`, `ofl/notosansarabic/NotoSansArabic[wdth,wght].ttf` and
`ofl/notosanshebrew/NotoSansHebrew[wdth,wght].ttf` (downloaded 2026-12-16). They were reduced
with fontTools 4.69 to keep the binary within its size budget: the width axis pinned at 100,
the weight axis kept, hinting dropped, only the scripts' basic blocks kept:

```sh
fonttools varLib.instancer NotoSansArabic[wdth,wght].ttf wdth=100 -o ar-wght.ttf
fonttools subset ar-wght.ttf --unicodes="U+0600-06FF,U+200C-200F,U+0020,U+00A0,U+FDF2,U+FDFC" \
    --layout-features='*' --no-hinting --desubroutinize --output-file=NotoSansArabic-Subset.ttf
fonttools varLib.instancer NotoSansHebrew[wdth,wght].ttf wdth=100 -o he-wght.ttf
fonttools subset he-wght.ttf --unicodes="U+0590-05FF,U+FB1D-FB4F,U+20AA,U+200E,U+200F,U+0020,U+00A0" \
    --layout-features='*' --no-hinting --output-file=NotoSansHebrew-Subset.ttf
```

The copyright notices declare no Reserved Font Name, so the subsets keep the family names
the text system looks them up by.
