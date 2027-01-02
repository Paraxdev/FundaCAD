# 3D mouse

!!! note
    The released versions of FundaCAD 2 do not have this plugin yet. It works only in a FundaCAD you built from source with the feature `dev-plugins`.

If you have a 3D mouse, this plugin lets you fly around the model with its puck. It adds its items to the View menu.

The puck only changes the view, never the model. Pick how it moves in the View menu.

1. SpaceMouse: Object Mode turns the view the way you would turn a part held in your hand. This is the default.
2. SpaceMouse: Camera Mode flies the camera around the part instead.

Button 1 fits the view and button 2 returns to the isometric view.

View, 3D Mouse Settings opens its settings.

1. Mode picks Object mode or Camera mode, as the View menu does.
2. Pan, Zoom and Rotate set the speeds.
3. Deadzone: raise it if the view creeps.
4. Cross-axis filter stops a hard tilt from also zooming.
5. Axis mapping picks which puck motion does what, or inverts it. Live axes shows which bar moves as you push.

## Linux

With `spacenavd` running, FundaCAD reads the mouse through it and needs nothing else. Your `spnavcfg` settings apply here too.

Without it, FundaCAD reads the mouse itself from `/dev/input`, and if that is closed to you, from its `hidraw` device. If it finds the mouse but cannot read it, a message says so. Fix it one of two ways.

1. Start `spacenavd` with `sudo systemctl enable --now spacenavd`.
2. Add a device rule with the command below, then replug the mouse. Older mice from Logitech have `046d` in place of `256f`.

```bash
echo 'SUBSYSTEM=="input|hidraw", ATTRS{idVendor}=="256f", TAG+="uaccess"' | sudo tee /etc/udev/rules.d/70-3d-mouse.rules
```

### Flatpak

The Flatpak reads the mouse from `/dev/input` or through `spacenavd`, without any more rights. If a message says it cannot read the mouse, follow one of the two steps above.

For a mouse that answers only over `hidraw`, give the Flatpak every device with this command, then restart FundaCAD. It needs the device rule from step 2 as well.

```bash
flatpak override --user --device=all dev.fundacad.Experimental
```

To take that right back, run `flatpak override --user --reset dev.fundacad.Experimental`.
