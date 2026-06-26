load("scripts/lib/helpers.star", "tap_key")

log("example started")
tap_key("A")
wait_ms(200)
move_rel(30, 0)
click("left")

# Example guarded CV feedback:
# if pixel_matches(100, 100, 255, 0, 0, 12):
#     log("pixel matched")
#
# if region_avg_matches(10, 10, 80, 40, 32, 32, 32, 8):
#     log("region average matched")
#
# if template_match("assets/button.png", 0, 0, 0, 0, 0.92):
#     move_to_last_match_center()
#     click("left")
