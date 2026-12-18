// Number formats the live sections share.

export const whole = new Intl.NumberFormat('en-US', { maximumFractionDigits: 0 }).format
export const oneDecimal = new Intl.NumberFormat('en-US', { maximumFractionDigits: 1 }).format
export const twoDecimals = new Intl.NumberFormat('en-US', { minimumFractionDigits: 2, maximumFractionDigits: 2 }).format
export const millions = (n: number) => `${oneDecimal(n / 1e6)} M`
export const percent = (n: number) => `${oneDecimal(n)}%`
