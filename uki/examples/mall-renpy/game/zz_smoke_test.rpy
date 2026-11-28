## Smoke test of the example: renpy.py <project> test smoke  (screenshots go to <project>/tests/screenshots/)
testcase smoke:
    click "Start"
    pause 1.0
    click
    pause 0.5
    click
    pause 0.5
    click
    pause 0.5
    click
    pause 0.5
    click "Snip hair salon"
    pause 0.5
    click
    pause 1.0
    click
    pause 1.0
    click "Sidelocks"
    pause 0.5
    run Function(wear, place("salon")["racks"][0], 20)
    run Function(paint, place("salon")["racks"][5], "E04080")
    run Function(set_alpha, place("boutique")["racks"][0], 0, 64)
    pause 1.0
    screenshot "1_salon.png"
    click "Done"
    pause 0.5
    click
    pause 0.5
    click "Lace & Co. underwear"
    pause 0.5
    click
    pause 1.0
    click "Step into the fitting room"
    pause 1.0
    screenshot "2_undies.png"
    click "Done"
    pause 0.5
    click
    pause 0.5
    click "Corner pharmacy"
    pause 0.5
    click
    pause 0.5
    click "Grow pill"
    pause 0.5
    click "Big-head pill"
    pause 0.5
    screenshot "3_pharmacy.png"
    run Quit(confirm=False)
