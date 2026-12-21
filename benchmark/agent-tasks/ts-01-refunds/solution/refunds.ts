// Purpose: Check refund permissions for a paid order.
// Invariants: Cancellation blocks everyone. Reviewers need an open dispute.
// Verify: node --test

export type Order = {
  paid: boolean;
  cancelled: boolean;
  owner: string;
  reviewers: string[];
  disputeOpen: boolean;
};

export function canRefund(order: Order, user: string): boolean {
  if (!order.paid || order.cancelled) return false;
  return order.owner === user || (order.disputeOpen && order.reviewers.includes(user));
}
