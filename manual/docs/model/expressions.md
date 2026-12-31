# Expressions

An expression is a small calculation you type where a number goes, such as `width / 2`. Parameter names work in the value box of a running tool such as Extrude, in a step's values in the History card, on sketch dimensions and in the Parameters dialog.

Type `width / 4` in the value box of Extrude, and the depth stays tied to width, so it follows when width changes. A name that does not exist is refused, and the box says which one.

![Sketch dimensions with an fx in front of the ones that follow an expression](../img/dimensions-from-parameters.png)

## Writing one

1. Put a name and an equals sign first, as in `hole = width / 5`, to name the result. This works in a tool's value box, in a step's values and on sketch dimensions. The name must be a new one.
2. Units are mm, cm, in, deg and rad, so `1 in` is 25.4 mm.
3. Without a unit, a length is mm and an angle is degrees.
4. Use `+`, `-`, `*`, `/`, `^` for powers, brackets, and `PI`.
5. In a language that writes a decimal comma, such as Deutsch, Français and Español, type `width * 1,5` and it works. FundaCAD saves it as `width * 1.5`, so the file reads the same in every language. In English a comma in an expression is refused. Saved expressions show back with the comma in those languages, in the Parameters table, the field boxes and the tooltips.

## Fractions on the number pad

For a length, tap **½** to see fractions from halves to 512ths. Use **+** and **−** to change the top number. Each key shows the value it will enter.

For a length of two and three eighths of an inch, enter `2`, tap **½**, then **Mixed**. Tap **+** twice and choose **2 3/8**. Choose **in** in the unit list. The result is 60.325 mm.

## Functions

| Kind | Functions |
|---|---|
| Rounding | floor, ceil, round, abs |
| Square root | sqrt |
| Angles, in degrees | sin, cos, tan, asin, acos, atan |
| Choosing | min, max, if |

Separate the values inside the brackets with a semicolon, not a comma, as in `max(2; wall)`.

## Comparisons

`>`, `>=`, `<`, `<=`, `==` and `!=` give 1 when true and 0 when false. Join them with `&&` for and, `||` for or, and `!` for not.

So `if(height > 60; 3; 2)` makes a wall 3 mm on tall parts and 2 mm on short ones.
