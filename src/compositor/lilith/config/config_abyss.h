/*
 * The abyss: Super+Shift+1..9 store a window, Super+1..9 bring them back (docs/ABYSS.md).
 */

#define abyssmost  8     /* windows in each of the nine places */
#define abyssall   24    /* and in all of them together: every one keeps its last picture in memory */
#define abyssidle  30.0  /* seconds after which the choice of Super+0 closes by itself */
