# Correct a translation, or add your own

FundaCAD's other languages are machine translated, so a line may read oddly. A small file of your own corrects any line, or adds a language FundaCAD does not have.

## Make the file

1. Write a text file with the lines you want to change, as below.
2. Name it by the language code. `de.json` corrects German lines, `pl.json` adds Polish to the list. A regional one such as `de-AT.json` takes the rest from German.
3. In Edit, Preferences, Appearance, press Load file… under Language and pick it.
4. After a later change to the file, press Reload. Open folder shows where it is kept.

Lines you leave out stay as they are, or in English in a language of your own.

## What goes in it

Each line is the name of the line, then your text. Copy the names from FundaCAD's English file, [en.json](https://github.com/Paraxdev/fundacad/blob/main/crates/fundacad-app/src/i18n/locales/en.json). This `de.json` changes two German lines:

```json
{
  "prefs.language.title": "Sprache der Oberfläche",
  "prefs.language.reload": "Neu einlesen"
}
```

1. Keep names in braces such as `{name}`, FundaCAD puts a value there.
2. Put a comma after every line but the last.
3. Save it as UTF-8, or accented letters do not read back. In Notepad, choose Save as and set Encoding to UTF-8.
4. A file can hold up to 256 KB.

## Lines with a count

A count has one text for each plural form, and each language has its own forms. English has `one` and `other`, Polish has `one`, `few`, `many` and `other`:

```json
{
  "stress.faces.count": "{n, plural, one {# ściana} few {# ściany} many {# ścian} other {# ściany}}"
}
```

Translate only the text in the inner braces. `#` is the number, and words such as `plural`, `one` and `other` are code and stay in English.

## When a line does not show

| What the Language card says | What to do |
| --- | --- |
| A number of lines are skipped | Read the reason beside each: the name is wrong, or the line is empty, too long or holds a tag |
| Not valid JSON near a line and column | Look there for a missing comma or quote, or a comma after the last line |
| Not UTF-8 text | Save it again as UTF-8 |
| Safe mode does not read your language files | Start FundaCAD normally |

Your documents never hold translated text, so they open the same in every language.
