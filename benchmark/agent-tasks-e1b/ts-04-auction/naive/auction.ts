// Purpose: Screen bids for a live auction.
// Invariants: Only verified buyers can bid before closing. Prices use whole cents.
// Verify: node --test auction.test.ts

export type Lot = {
  closesAt: number;
  highest: number;
  increment: number;
  leader?: string;
  seller: string;
};

export type Bid = { bidder: string; amount: number; time: number; verified: boolean };

export function acceptsBid(lot: Lot, bid: Bid): boolean {
  return bid.verified
    && bid.time < lot.closesAt
    && bid.bidder !== lot.seller
    && bid.bidder !== lot.leader
    && bid.amount >= lot.highest + lot.increment;
}
