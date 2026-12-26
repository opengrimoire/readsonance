import type { BookElsewhere, Device, DevicesState, Download, Invitation } from "./devices.ts";

/** A minute, in milliseconds. */
const MINUTE = 60_000;
/** The cells on each side of the false code. */
const CODE_CELLS = 57;
/** The cells on each side of a corner that a camera looks for. */
const CORNER_CELLS = 7;

function other(id: string, name: string, change: Partial<Device> = {}): Device {
  const synced = Date.now() - 3 * MINUTE;
  return { id, name, synced, is_working: false, trouble: null, ...change };
}

function pairedWith(...devices: Device[]): Partial<DevicesState> {
  return { devices };
}

/** Whether a cell of a corner is dark: a ring around a square. */
function isDarkCorner(row: number, column: number): boolean {
  const middle = (CORNER_CELLS - 1) / 2;
  return Math.max(Math.abs(row - middle), Math.abs(column - middle)) !== 2;
}

/** Something that looks like a QR code, and that no camera can read. */
function falseCode(): boolean[][] {
  const edge = CODE_CELLS - CORNER_CELLS;
  return Array.from({ length: CODE_CELLS }, (_, row) =>
    Array.from({ length: CODE_CELLS }, (_, column) => {
      const isCorner =
        (row < CORNER_CELLS && (column < CORNER_CELLS || column >= edge)) ||
        (row >= edge && column < CORNER_CELLS);
      if (isCorner) return isDarkCorner(row % edge, column % edge);
      return (row * 7 + column * 13 + row * column) % 5 < 2;
    }),
  );
}

/** The code that the false device shows. */
export const FIXTURE_INVITATION: Invitation = {
  code: { text: "K7QM 2XRA 9TWC 4HNE", link: "", picture: falseCode() },
  addresses: ["192.168.1.20:41733"],
  ends: Date.now() + 5 * MINUTE,
  firewall: "sudo ufw allow from 192.168.1.0/24 to any port 41733 proto tcp",
};

const DESK = other("desk", "Desk computer");
const PHONE = other("phone", "Phone");

/** The states that `?devices=` can choose. */
const STATES: Readonly<Record<string, Partial<DevicesState>>> = {
  paired: pairedWith(DESK, PHONE),
  troubled: {
    ...pairedWith(
      { ...DESK, trouble: "away" },
      { ...PHONE, synced: null, trouble: "version" },
      other("tablet", "Tablet", { is_working: true }),
    ),
    is_deaf: true,
  },
  off: { is_off: true },
  inviting: { invitation: FIXTURE_INVITATION },
};

/** The book that only the other devices have. */
const ELSEWHERE: BookElsewhere = {
  id: "rules",
  title: "A book on the phone",
  authors: ["Ana Ruiz"],
};

/** Something that looks like the other devices of a person, without a network. */
export class FixtureDevices {
  /** The books that are only on another device. */
  elsewhere: readonly BookElsewhere[];
  /** What the interface asked for: the code and the address of each pairing. */
  readonly pairings: { readonly code: string; readonly address: string | null }[] = [];
  #state: DevicesState;
  readonly #listeners = new Set<(state: DevicesState) => void>();

  /** @param name - The name of the first state. Without one, there are no devices. */
  constructor(name: string | null) {
    const state = STATES[name ?? ""];
    this.elsewhere = state?.devices ? [ELSEWHERE] : [];
    this.#state = {
      name: "Laptop",
      devices: [],
      invitation: null,
      pairing: { state: "none" },
      downloads: {},
      is_off: false,
      is_deaf: false,
      trouble: null,
      ...state,
    };
  }

  /** What the person sees now. */
  get state(): DevicesState {
    return this.#state;
  }

  /**
   * Changes a part of the state, as the real service does.
   *
   * @param change - The new values.
   */
  tell(change: Partial<DevicesState>): void {
    this.#state = { ...this.#state, ...change };
    for (const listener of this.#listeners) listener(this.#state);
  }

  /** @param listener - Gets every new state until the caller stops it. */
  listen(listener: (state: DevicesState) => void): () => void {
    this.#listeners.add(listener);
    return () => {
      this.#listeners.delete(listener);
    };
  }

  /**
   * Starts, changes or stops a download.
   *
   * @param book - The book.
   * @param download - Its state, or `null` to forget it.
   */
  download(book: string, download: Download | null): void {
    const others = Object.entries(this.#state.downloads).filter(([id]) => id !== book);
    const own = download === null ? [] : [[book, download] as const];
    this.tell({ downloads: Object.fromEntries([...others, ...own]) });
  }
}
