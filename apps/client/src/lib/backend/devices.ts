import type { Locator } from "../reader/locator.ts";

/** Why something between two devices failed. Each one has a text in the catalogs. */
export type DeviceTrouble =
  /** The device is not on this network, is off, or a firewall closes it. */
  | "away"
  /** The other device does not trust this one any more. */
  | "unpaired"
  /** The code is wrong, too old or already used. */
  | "code"
  /** No device on the network shows the code. */
  | "not-found"
  /** The text is not a code. */
  | "not-a-code"
  | "time"
  | "version"
  | "no-book"
  | "too-many"
  | "failed";

/** Another device of the person. */
export interface Device {
  readonly id: string;
  readonly name: string;
  /** When both had the same data, in milliseconds since 1970. */
  readonly synced: number | null;
  /** Whether both exchange data now. */
  readonly is_working: boolean;
  /** Why the last exchange failed. */
  readonly trouble: DeviceTrouble | null;
}

/** The code that this device shows. */
export interface Invitation {
  readonly code: {
    /** For a person who types it. */
    readonly text: string;
    readonly link: string;
    /** The link for a camera: rows of cells, where `true` is dark. */
    readonly picture: readonly (readonly boolean[])[];
  };
  /** Where this device listens, for a network that does not let devices find each other. */
  readonly addresses: readonly string[];
  /** When it stops working, in milliseconds since 1970. */
  readonly ends: number;
  /** The command that opens the firewall, if this system needs one. */
  readonly firewall: string | null;
}

/** What came of the code of another device. */
export type Pairing =
  | { readonly state: "none" | "searching" }
  | { readonly state: "failed"; readonly trouble: DeviceTrouble };

/** A book that comes from another device. */
export interface Download {
  /** The bytes that are here. */
  readonly here: number;
  /** The size of the file. It is 0 until the other device answers. */
  readonly bytes: number;
  /** Why it stopped. */
  readonly trouble: DeviceTrouble | null;
}

/** What the person sees about their devices. */
export interface DevicesState {
  /** The name of this device. */
  readonly name: string;
  readonly devices: readonly Device[];
  readonly invitation: Invitation | null;
  readonly pairing: Pairing;
  /** The books that are coming, and those that failed, by their IDs. */
  readonly downloads: Readonly<Partial<Record<string, Download>>>;
  /** Whether nothing works with other devices until the app starts again. */
  readonly is_off: boolean;
  /** Whether this device cannot listen, so the others cannot call it. */
  readonly is_deaf: boolean;
  /** Why the last thing that the person asked for failed here. */
  readonly trouble: DeviceTrouble | null;
}

/** A book that the person added on another device, and that has no file here. */
export interface BookElsewhere {
  readonly id: string;
  readonly title: string | null;
  readonly authors: readonly string[];
}

/** Where the person read last on another device. */
export interface PlaceElsewhere {
  /** The name of the device, or `null` when this one does not know it any more. */
  readonly device: string | null;
  readonly place: Locator;
}
