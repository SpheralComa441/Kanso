// What Kanso makes of the controllers' buttons: run with `npm run test:web`.
import { strict as assert } from "node:assert";
import { describe, it } from "node:test";
import {
  ECHO_MS,
  EchoFilter,
  HOLD_MS,
  HOLD_REPEAT_MS,
  INITIAL_REPEAT_MS,
  PadReader,
  padKind,
  padLabel,
  PadWatch,
  STUCK_MS,
  type PadEvent,
  type PadState,
} from "../../src/lib/gamepad.ts";
import { nearestBox, type Box } from "../../src/lib/spatialFocus.ts";

const A = 0;
const B = 1;
const MENU = 9;
const DOWN = 13;

function pad(held: number[] = [], axes: [number, number] = [0, 0], index = 0): PadState {
  return {
    id: "Xbox 360 Controller (XInput STANDARD GAMEPAD)",
    index,
    axes: [...axes, 0, 0],
    buttons: Array.from({ length: 17 }, (_, i) => ({ pressed: held.includes(i), value: held.includes(i) ? 1 : 0 })),
  };
}

const told = (events: PadEvent[]) =>
  events.map((event) =>
    event.type === "direction" ? `${event.direction}${event.repeat ? " again" : ""}` : `${event.type} ${event.button}`
  );

describe("a controller", () => {
  it("tells a press once, however long the button is down", () => {
    const reader = new PadReader();
    assert.deepEqual(told(reader.read([pad()], 0, true)), []);
    assert.deepEqual(told(reader.read([pad([A])], 16, true)), ["press a"]);
    assert.deepEqual(told(reader.read([pad([A])], 32, true)), []);
    assert.deepEqual(told(reader.read([pad()], 48, true)), []);
    assert.deepEqual(told(reader.read([pad([A, B])], 64, true)), ["press a", "press b"]);
  });

  it("tells once that a button is held", () => {
    const reader = new PadReader();
    assert.deepEqual(told(reader.read([pad([MENU])], 0, true)), ["press menu"]);
    assert.deepEqual(told(reader.read([pad([MENU])], HOLD_MS - 1, true)), []);
    assert.deepEqual(told(reader.read([pad([MENU])], HOLD_MS, true)), ["hold menu"]);
    assert.deepEqual(told(reader.read([pad([MENU])], HOLD_MS * 3, true)), []);
    reader.read([pad()], HOLD_MS * 3 + 16, true);
    assert.deepEqual(told(reader.read([pad([MENU])], HOLD_MS * 4, true)), ["press menu"], "let go and pressed anew");
  });

  it("repeats a direction that is kept", () => {
    const reader = new PadReader();
    assert.deepEqual(told(reader.read([pad([DOWN])], 0, true)), ["down"]);
    assert.deepEqual(told(reader.read([pad([DOWN])], INITIAL_REPEAT_MS - 1, true)), []);
    assert.deepEqual(told(reader.read([pad([DOWN])], INITIAL_REPEAT_MS, true)), ["down again"]);
    assert.deepEqual(told(reader.read([pad([DOWN])], INITIAL_REPEAT_MS + HOLD_REPEAT_MS - 1, true)), []);
    assert.deepEqual(told(reader.read([pad([DOWN])], INITIAL_REPEAT_MS + HOLD_REPEAT_MS, true)), ["down again"]);
    assert.deepEqual(told(reader.read([pad([], [0.9, 0])], 500, true)), ["right"], "a new direction is told at once");
    assert.deepEqual(told(reader.read([pad([], [0.3, -0.3])], 516, true)), []);
  });

  it("takes a stick pushed diagonally as going where it is pushed the most", () => {
    assert.deepEqual(told(new PadReader().read([pad([], [0.8, -0.6])], 0, true)), ["right"]);
    assert.deepEqual(told(new PadReader().read([pad([], [-0.6, -0.8])], 0, true)), ["up"]);
  });

  it("is ignored while another window has the focus, and what is still held on coming back too", () => {
    const reader = new PadReader();
    assert.deepEqual(told(reader.read([pad([A, DOWN])], 0, false)), [], "the game's, not Kanso's");
    assert.deepEqual(told(reader.read([pad([A, DOWN])], 1000, true)), []);
    assert.deepEqual(told(reader.read([pad([A, DOWN])], 5000, true)), [], "never becomes a held button either");
    assert.deepEqual(told(reader.read([pad([DOWN])], 5016, true)), []);
    assert.deepEqual(told(reader.read([pad([A])], 5032, true)), ["press a"]);
    assert.deepEqual(told(reader.read([pad([DOWN])], 5048, true)), ["down"]);
  });

  it("takes note only at the first look after coming back", () => {
    const reader = new PadReader();
    reader.skipNext();
    assert.deepEqual(told(reader.read([pad([A])], 0, true)), []);
    assert.deepEqual(told(reader.read([pad([A])], 16, true)), []);
    assert.deepEqual(told(reader.read([pad([B])], 32, true)), ["press b"]);
  });

  it("counts once a press that a virtual controller repeats", () => {
    const reader = new PadReader();
    assert.deepEqual(told(reader.read([pad([A]), null, pad([A], [0, 0], 2)], 0, true)), ["press a"]);
    reader.read([pad(), null, pad([], [0, 0], 2)], 100, true);
    assert.deepEqual(told(reader.read([pad([B]), null, pad([], [0, 0], 2)], 200, true)), ["press b"]);
    assert.deepEqual(told(reader.read([pad([B]), null, pad([B], [0, 0], 2)], 216, true)), [], "a frame later");
    // Two people, each with their own
    reader.read([pad(), null, pad([], [0, 0], 2)], 300, true);
    assert.deepEqual(told(reader.read([pad([A]), null, pad([], [0, 0], 2)], 400, true)), ["press a"]);
    assert.deepEqual(told(reader.read([pad([A]), null, pad([A], [0, 0], 2)], 700, true)), ["press a"]);
  });
});

describe("the echo of a command", () => {
  it("is dropped when it comes from another source right after", () => {
    const filter = new EchoFilter();
    assert.ok(filter.accept("pad", "confirm", 1000));
    assert.ok(!filter.accept("keyboard", "confirm", 1010), "Steam Input also pressed Enter");
    assert.ok(filter.accept("keyboard", "back", 1010), "another command is no echo");
    assert.ok(filter.accept("pad", "confirm", 1020), "the same source may go fast");
    assert.ok(filter.accept("keyboard", "confirm", 1020 + ECHO_MS));
  });

  it("does not stop a direction that both sources repeat", () => {
    const filter = new EchoFilter();
    assert.ok(filter.accept("keyboard", "down", 0));
    assert.ok(!filter.accept("pad", "down", 12));
    // The controller's own repetition starts first, and the keyboard's stays its echo
    assert.ok(filter.accept("pad", "down", 262));
    for (let at = 300; at < 370; at += 33) assert.ok(!filter.accept("keyboard", "down", at));
    assert.ok(filter.accept("pad", "down", 377));
  });
});

describe("the kind of controller", () => {
  it("is told from its name", () => {
    assert.equal(padKind("Xbox 360 Controller (XInput STANDARD GAMEPAD)"), "xbox");
    assert.equal(padKind("DualSense Wireless Controller (STANDARD GAMEPAD Vendor: 054c Product: 0ce6)"), "playstation");
    assert.equal(padKind("Pro Controller (STANDARD GAMEPAD Vendor: 057e Product: 2009)"), "nintendo");
    assert.equal(padKind("8BitDo Ultimate (Vendor: 2dc8 Product: 3106)"), "xbox");
    assert.equal(padKind(""), "xbox");
  });

  it("is told from the names WebKit gives them on a Mac too", () => {
    assert.equal(padKind("Xbox Wireless Controller Extended Gamepad"), "xbox");
    assert.equal(padKind("DualSense Wireless Controller Extended Gamepad"), "playstation");
    assert.equal(padKind("Pro Controller Extended Gamepad"), "nintendo");
    assert.equal(padKind("54c-ce6-Wireless Controller"), "playstation");
    assert.equal(padKind("57e-2009-Gamepad"), "nintendo");
    assert.equal(padKind("154c-57e-Gamepad"), "xbox", "another maker's numbers");
  });

  it("gives its buttons the signs that are on them", () => {
    assert.equal(padLabel("playstation", "a", false), padLabel("playstation", "a", true));
    assert.equal(padLabel("xbox", "a", true), "A");
    // Windows tells a Nintendo controller's buttons by their place, macOS by their letter
    assert.deepEqual((["a", "b", "x", "y"] as const).map((one) => padLabel("nintendo", one, false)), ["B", "A", "Y", "X"]);
    assert.deepEqual((["a", "b", "x", "y"] as const).map((one) => padLabel("nintendo", one, true)), ["A", "B", "X", "Y"]);
    assert.equal(padLabel("nintendo", "lt", true), "ZL");
  });
});

describe("the control to focus next", () => {
  const box = (left: number, top: number, width = 100, height = 40): Box => ({ left, top, width, height });

  it("is the closest one along the direction", () => {
    const boxes = [box(0, 100), box(120, 100), box(240, 100), box(120, 300)];
    assert.equal(nearestBox(box(120, 0), boxes, "down"), 1);
    assert.equal(nearestBox(box(120, 100), boxes, "right"), 2);
    assert.equal(nearestBox(box(120, 100), boxes, "left"), 0);
    assert.equal(nearestBox(box(120, 100), boxes, "down"), 3);
    assert.equal(nearestBox(box(120, 100), boxes, "up"), -1, "nothing that way");
  });
});

describe("a controller in use", () => {
  it("is busy while a button is down and for a moment after", () => {
    const watch = new PadWatch();
    watch.see([pad()], 0);
    assert.ok(!watch.isBusy(0), "a controller on the table keeps nobody out");
    watch.see([pad([MENU])], 100);
    assert.ok(watch.isBusy(100), "whatever key Steam sends with it is the same press");
    watch.see([pad([MENU])], 900);
    assert.ok(watch.isBusy(900));
    watch.see([pad()], 1000);
    assert.ok(watch.isBusy(1000 + ECHO_MS - 1));
    assert.ok(!watch.isBusy(1000 + ECHO_MS));
  });

  it("counts from the first press, when the browser shows the controller", () => {
    const watch = new PadWatch();
    watch.see([null], 0);
    watch.see([pad([A])], 16);
    assert.ok(watch.isBusy(16));
  });

  it("is busy with a stick too, and moves the pointer with less", () => {
    const watch = new PadWatch();
    watch.see([pad()], 0);
    assert.ok(!watch.isNudged(0));
    watch.see([pad([], [0.35, 0])], 100);
    assert.ok(!watch.isBusy(100));
    assert.ok(watch.isNudged(100));
    watch.see([pad([], [0.9, 0])], 200);
    assert.ok(watch.isBusy(200));
    watch.see([pad()], 300);
    assert.ok(!watch.isBusy(300 + ECHO_MS));
    assert.ok(!watch.isNudged(300 + ECHO_MS));
  });

  it("does not keep the keyboard out for what is stuck or rests at one end", () => {
    const watch = new PadWatch();
    const wheel = (held: number[] = []) => pad(held, [0, -1]);
    watch.see([wheel()], 0);
    assert.ok(!watch.isBusy(0), "a pedal at rest");
    assert.ok(!watch.isNudged(0), "the mouse still shows its pointer");
    watch.see([wheel([A])], 100);
    assert.ok(watch.isBusy(100));
    watch.see([wheel([A])], 100 + STUCK_MS);
    assert.ok(!watch.isBusy(100 + STUCK_MS), "a button under a cushion");
    watch.see([wheel([A, B])], 6000);
    watch.see([wheel([A])], 6100);
    assert.ok(!watch.isBusy(6100 + ECHO_MS), "another button does not wake the stuck one");
  });

  it("lets go of a controller that was unplugged with a button down", () => {
    const watch = new PadWatch();
    watch.see([pad([A])], 0);
    watch.see([null], 50);
    assert.ok(!watch.isBusy(50 + ECHO_MS));
  });
});
