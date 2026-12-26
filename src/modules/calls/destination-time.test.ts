import { describe, expect, it } from 'vitest';
import { destinationTime, localInput, reminderTime } from './destination-time';

describe('Call plan time', () => {
  it('uses the selected destination at the date of the reminder', () => {
    const winter = new Date('2026-12-24T16:40:00Z');
    const summer = new Date('2026-06-24T16:40:00Z');
    expect(destinationTime('America/Chicago', winter)).toBe('10:40 in Chicago');
    expect(destinationTime('America/Chicago', summer)).toBe('11:40 in Chicago');
    expect(destinationTime('Asia/Tokyo', winter, true)).toContain('25 Dec');
  });

  it('does not use the device clock as a substitute for an unknown destination', () => {
    expect(destinationTime('', new Date())).toBeNull();
    expect(destinationTime('Unknown/City', new Date())).toBeNull();
  });

  it('preserves local minutes and rejects an invalid or missing date', () => {
    const date = new Date(2026, 11, 24, 10, 40);
    expect(reminderTime(localInput(date))).toEqual(date);
    expect(reminderTime('2026-02-30T11:00')).toBeNull();
    expect(reminderTime('')).toBeNull();
  });
});
