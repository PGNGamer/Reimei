// The Windows key with Up, Down and M, the way Windows does it. Left and Right
// are KWin's own. KWin's other meanings of these keys are taken off once for
// each user by /usr/libexec/reimei-look, otherwise it would keep them.

const MAXIMIZED = 3;

// where a snapped window sits: { left, tall, top }, or null for a loose one
function place(window) {
    const spot = window.tile ? window.tile.relativeGeometry : null;
    if (!spot || spot.width > 0.9) {
        return null;
    }
    // by its middle, because the line between two snapped windows can be moved
    return { left: spot.x + spot.width / 2 < 0.5, tall: spot.height > 0.9, top: spot.y + spot.height / 2 < 0.5 };
}

function current() {
    const window = workspace.activeWindow;
    return window && window.normalWindow && !window.fullScreen ? window : null;
}

function up() {
    const window = current();
    if (!window) {
        return;
    }
    const spot = place(window);
    if (spot && spot.tall) {
        spot.left ? workspace.slotWindowQuickTileTopLeft() : workspace.slotWindowQuickTileTopRight();
    } else if (spot && !spot.top) {
        workspace.slotWindowQuickTileTop();      // from a lower quarter back to the half
    } else if (window.maximizable && window.maximizeMode !== MAXIMIZED) {
        window.setMaximize(true, true);
    }
}

function down() {
    const window = current();
    if (!window) {
        return;
    }
    const spot = place(window);
    if (window.maximizeMode === MAXIMIZED) {
        window.setMaximize(false, false);
    } else if (spot && spot.tall) {
        spot.left ? workspace.slotWindowQuickTileBottomLeft() : workspace.slotWindowQuickTileBottomRight();
    } else if (spot && spot.top) {
        workspace.slotWindowQuickTileBottom();   // from an upper quarter back to the half
    } else if (window.minimizable) {
        window.minimized = true;
    }
}

let put = [];

function everything() {
    const desktop = workspace.currentDesktop;
    const open = workspace.stackingOrder.filter(window => window.normalWindow && window.minimizable && !window.minimized
        && (window.onAllDesktops || window.desktops.some(other => other.id === desktop.id)));
    if (open.length > 0) {
        put = open;
        open.forEach(window => window.minimized = true);
    }
}

function back() {
    const known = workspace.stackingOrder;
    put.filter(window => known.includes(window)).forEach(window => window.minimized = false);
    put = [];
}

registerShortcut("ReimeiWindowUp", "Maximize the Window or Move It Up", "Meta+Up", up);
registerShortcut("ReimeiWindowDown", "Restore, Move Down or Minimize the Window", "Meta+Down", down);
registerShortcut("ReimeiMinimizeAll", "Minimize All Windows", "Meta+M", everything);
registerShortcut("ReimeiMinimizeAllBack", "Bring the Minimized Windows Back", "Meta+Shift+M", back);
