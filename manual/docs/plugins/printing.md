# Printer connection

!!! note
    The released versions of FundaCAD 2 do not have this plugin yet. It works only in a FundaCAD you built from source with the feature `dev-plugins`. In a released one, [export the part](../files/export.md) and open the file in your slicer.

This plugin takes a model from FundaCAD to your slicer, and sends sliced jobs to a Moonraker printer on your local network. Its commands are under Print on the rail and in the File menu.

| Command | What it does |
| --- | --- |
| Send to Slicer… | Opens the bodies in OrcaSlicer, Bambu Studio or PrusaSlicer |
| Update in Slicer | Writes the same file again, then use Reload from disk in the slicer |
| Send to Printer… | Sends a sliced `.gcode` file to the printer and starts it |
| Camera… | Shows the printer's camera |
| Printers… | Adds, edits and picks your printers |

## Send to your slicer

1. Choose Send to Slicer….
2. Pick the Slicer, a File name and the Mesh resolution.
3. Tick Include hidden bodies if you want those too.
4. Press Send.

If no slicer is found, install one of the three. After a change in FundaCAD, Update in Slicer writes the file again.

## Add a printer

1. Choose Printers…, then Add printer.
2. Give it a Name and its Address, such as 192.168.1.50.
3. Set the Type, Snapmaker U1 or Moonraker.
4. Press Test connection.

With more than one printer, press Use on the one to send to. The plugin only reaches addresses on your local network. On macOS, allow FundaCAD under System Settings, Privacy & Security, Local Network, or the printer and its camera cannot be reached.

## Send a job

1. Slice the model and save the `.gcode`.
2. Choose Send to Printer… and pick that file.
3. Choose the toolhead that holds each filament.
4. Tick Auto bed leveling, Flow calibrate or Timelapse if you want them.
5. Press Upload & Print.

While the job runs, a pill near the bottom of the window shows its progress. Click Show camera on it to watch.
