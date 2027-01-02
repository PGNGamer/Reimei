#include "frame.h"

#include <KDecoration3/ScaleHelpers>
#include <KPluginFactory>

#include <QFontMetricsF>
#include <QPainter>
#include <QPainterPath>
#include <QTimer>
#include <QVariantAnimation>

#include <algorithm>
#include <cmath>
#include <vector>

K_PLUGIN_FACTORY_WITH_JSON(ReimeiFrameFactory, "frame.json", registerPlugin<Reimei::Frame>(); registerPlugin<Reimei::Button>();)

namespace Reimei
{

using KDecoration3::ColorGroup;
using KDecoration3::ColorRole;
using KDecoration3::DecorationButtonType;

namespace
{
// All in logical pixels; KWin scales them with the screen
constexpr qreal CornerRadius = 12;
constexpr qreal TitleBarMin = 34;
constexpr qreal ButtonWidth = 27; // what can be clicked; the bead in it is smaller
constexpr qreal BeadSize = 14;
constexpr qreal SideRoom = 8;
constexpr int ResizeRoom = 8;
constexpr qreal AloneSize = 21; // a button by itself: the bead with the ring around it

// Daybreak: open sky, the logo's blue, first light
const QColor Sky(0x8f, 0xd6, 0xf5);
const QColor Blue(0x02, 0x9f, 0xdb);
const QColor FirstLight(0xff, 0x86, 0x66);
const QColor Ink(0x07, 0x0e, 0x15);

int g_frames = 0;
std::shared_ptr<KDecoration3::DecorationShadow> g_shadow;
std::shared_ptr<KDecoration3::DecorationShadow> g_shadowInactive;

QColor withAlpha(QColor color, qreal alpha)
{
    color.setAlphaF(float(std::clamp(alpha, 0.0, 1.0)));
    return color;
}

QColor mix(const QColor &a, const QColor &b, qreal t)
{
    const auto at = [t](float x, float y) { return float(x + (y - x) * t); };
    return QColor::fromRgbF(at(a.redF(), b.redF()), at(a.greenF(), b.greenF()), at(a.blueF(), b.blueF()), at(a.alphaF(), b.alphaF()));
}

// Blurs one channel of coverage in place: three box blurs are close to a Gaussian
void blur(std::vector<float> &field, int width, int height, int radius)
{
    std::vector<float> other(field.size());
    const float weight = 1.0f / (2 * radius + 1);
    for (int pass = 0; pass < 3; ++pass) {
        for (int y = 0; y < height; ++y) {
            float sum = 0;
            const float *row = field.data() + size_t(y) * width;
            for (int x = -radius; x < width; ++x) {
                sum += x + radius < width ? row[x + radius] : 0;
                sum -= x - radius - 1 >= 0 ? row[x - radius - 1] : 0;
                if (x >= 0) {
                    other[size_t(y) * width + x] = sum * weight;
                }
            }
        }
        for (int x = 0; x < width; ++x) {
            float sum = 0;
            for (int y = -radius; y < height; ++y) {
                sum += y + radius < height ? other[size_t(y + radius) * width + x] : 0;
                sum -= y - radius - 1 >= 0 ? other[size_t(y - radius - 1) * width + x] : 0;
                if (y >= 0) {
                    field[size_t(y) * width + x] = sum * weight;
                }
            }
        }
    }
}

struct Layer {
    int spread; // how far it reaches
    int down; // how far it falls below the window
    qreal strength;
};

// One stretchable picture of the shadow, shared by all windows
std::shared_ptr<KDecoration3::DecorationShadow> makeShadow(const QList<Layer> &layers)
{
    constexpr int reach = 72;
    constexpr int core = 2 * int(CornerRadius) + 2 * 34 + 1;
    constexpr int side = core + 2 * reach;

    std::vector<float> total(size_t(side) * side, 0.f);
    for (const Layer &layer : layers) {
        QImage shape(side, side, QImage::Format_Alpha8);
        shape.fill(0);
        QPainter painter(&shape);
        painter.setRenderHint(QPainter::Antialiasing);
        painter.setPen(Qt::NoPen);
        painter.setBrush(Qt::black);
        painter.drawRoundedRect(QRectF(reach, reach + layer.down, core, core), CornerRadius, CornerRadius);
        painter.end();
        std::vector<float> field(size_t(side) * side);
        for (int y = 0; y < side; ++y) {
            const uchar *line = shape.constScanLine(y);
            for (int x = 0; x < side; ++x) {
                field[size_t(y) * side + x] = line[x] / 255.f;
            }
        }
        blur(field, side, side, std::max(1, layer.spread / 3));
        for (size_t i = 0; i < field.size(); ++i) {
            const float add = field[i] * float(layer.strength);
            total[i] = total[i] + add * (1 - total[i]);
        }
    }

    QImage image(side, side, QImage::Format_ARGB32_Premultiplied);
    for (int y = 0; y < side; ++y) {
        auto *line = reinterpret_cast<QRgb *>(image.scanLine(y));
        for (int x = 0; x < side; ++x) {
            line[x] = qRgba(0, 0, 0, std::clamp(int(std::lround(total[size_t(y) * side + x] * 255)), 0, 255));
        }
    }
    // Nothing under the window itself, which may be see-through
    QPainter painter(&image);
    painter.setRenderHint(QPainter::Antialiasing);
    painter.setCompositionMode(QPainter::CompositionMode_DestinationOut);
    painter.setPen(Qt::NoPen);
    painter.setBrush(Qt::black);
    painter.drawRoundedRect(QRectF(reach, reach, core, core).adjusted(.5, .5, -.5, -.5), CornerRadius, CornerRadius);
    painter.end();

    auto shadow = std::make_shared<KDecoration3::DecorationShadow>();
    shadow->setPadding(QMarginsF(reach, reach, reach, reach));
    shadow->setInnerShadowRect(QRectF(side / 2, side / 2, 1, 1));
    shadow->setShadow(image);
    return shadow;
}
}

// ---------------------------------------------------------------- the frame

Frame::Frame(QObject *parent, const QVariantList &args)
    : KDecoration3::Decoration(parent, args)
{
    ++g_frames;
    connect(this, &QObject::destroyed, [] {
        if (--g_frames == 0) {
            g_shadow.reset();
            g_shadowInactive.reset();
        }
    });
}

bool Frame::isActive() const
{
    return window()->isActive();
}

bool Frame::isMaximized() const
{
    return window()->isMaximized();
}

bool Frame::touches(Qt::Edges edges) const
{
    return isMaximized() || (window()->adjacentScreenEdges() & edges);
}

bool Frame::isSnapped() const
{
    return isMaximized() || window()->adjacentScreenEdges();
}

qreal Frame::radius() const
{
    return isSnapped() ? 0 : CornerRadius;
}

qreal Frame::titleHeight() const
{
    const qreal text = QFontMetricsF(settings()->font()).height() + 12;
    return KDecoration3::snapToPixelGrid(std::max(TitleBarMin, text), window()->nextScale());
}

// A window rule can ask for the shadow without the title bar
bool Frame::hasBar() const
{
    return style() != KDecoration3::Style::Shadow;
}

void Frame::layoutLater()
{
    QTimer::singleShot(0, this, [this] { layoutFrame(); });
}

bool Frame::init()
{
    m_left = new KDecoration3::DecorationButtonGroup(KDecoration3::DecorationButtonGroup::Position::Left, this, &Button::create);
    m_right = new KDecoration3::DecorationButtonGroup(KDecoration3::DecorationButtonGroup::Position::Right, this, &Button::create);

    const auto relayout = [this] { layoutFrame(); };
    const auto later = [this] { layoutLater(); };
    const auto s = settings();
    connect(s.get(), &KDecoration3::DecorationSettings::fontChanged, this, relayout);
    connect(s.get(), &KDecoration3::DecorationSettings::reconfigured, this, later);
    connect(s.get(), &KDecoration3::DecorationSettings::decorationButtonsLeftChanged, this, later);
    connect(s.get(), &KDecoration3::DecorationSettings::decorationButtonsRightChanged, this, later);

    const auto w = window();
    connect(w, &KDecoration3::DecoratedWindow::activeChanged, this, [this] {
        layoutFrame();
        updateShadow();
        update();
    });
    connect(w, &KDecoration3::DecoratedWindow::captionChanged, this, [this] { update(titleBar()); });
    connect(w, &KDecoration3::DecoratedWindow::paletteChanged, this, [this] { layoutFrame(); });
    connect(w, &KDecoration3::DecoratedWindow::widthChanged, this, relayout);
    connect(w, &KDecoration3::DecoratedWindow::maximizedChanged, this, relayout);
    connect(w, &KDecoration3::DecoratedWindow::shadedChanged, this, relayout);
    connect(w, &KDecoration3::DecoratedWindow::adjacentScreenEdgesChanged, this, relayout);
    connect(w, &KDecoration3::DecoratedWindow::nextScaleChanged, this, relayout);

    layoutFrame();
    updateShadow();
    return true;
}

void Frame::layoutFrame()
{
    const qreal scale = window()->nextScale();
    const qreal top = hasBar() ? titleHeight() : 0;
    setBorders(QMarginsF(0, top, 0, 0));

    // The frame has no visible border; a few pixels around it still resize the window
    const qreal room = KDecoration3::snapToPixelGrid(ResizeRoom, scale);
    const qreal sides = window()->isMaximizedHorizontally() ? 0 : room;
    const qreal ends = window()->isMaximizedVertically() ? 0 : room;
    setResizeOnlyBorders(QMarginsF(sides, ends, sides, window()->isShaded() ? 0 : ends));

    // Inside the title bar, a narrow strip at the top resizes as well
    const qreal strip = !hasBar() || touches(Qt::TopEdge) ? 0 : KDecoration3::snapToPixelGrid(3, scale);
    setTitleBar(QRectF(0, strip, window()->width(), top - strip));

    // KWin cuts the program's own picture to the corners that it reaches
    const qreal r = KDecoration3::snapToPixelGrid(radius(), scale);
    setBorderRadius(hasBar() ? KDecoration3::BorderRadius(0, 0, r, r) : KDecoration3::BorderRadius(r));
    setOpaque(isMaximized());

    if (isMaximized()) {
        setBorderOutline(KDecoration3::BorderOutline());
    } else {
        const QColor bar = window()->color(isActive() ? ColorGroup::Active : ColorGroup::Inactive, ColorRole::TitleBar);
        const QColor edge = bar.lightnessF() < 0.5f ? withAlpha(mix(Sky, Qt::white, .55), isActive() ? .17 : .11) : withAlpha(Ink, isActive() ? .20 : .14);
        const qreal thickness = std::max(KDecoration3::pixelSize(scale), KDecoration3::snapToPixelGrid(1, scale));
        setBorderOutline(KDecoration3::BorderOutline(thickness, edge, KDecoration3::BorderRadius(r)));
    }
    layoutButtons();
}

void Frame::layoutButtons()
{
    // Every button is as tall as the title bar. At the edge of the screen the
    // outermost one reaches into the corner, so throwing the mouse there works.
    const qreal height = titleHeight();
    const auto place = [&](KDecoration3::DecorationButtonGroup *group, bool right) {
        const auto buttons = group->buttons();
        if (buttons.isEmpty()) {
            return;
        }
        if (!hasBar()) {
            for (KDecoration3::DecorationButton *button : buttons) {
                button->setEnabled(false);
                button->setGeometry(QRectF());
            }
            return;
        }
        for (KDecoration3::DecorationButton *button : buttons) {
            button->setGeometry(QRectF(0, 0, ButtonWidth, height));
            static_cast<Button *>(button)->setOuterRoom(0, 0);
        }
        group->setSpacing(0);
        auto *outer = static_cast<Button *>(right ? buttons.last() : buttons.first());
        outer->setGeometry(QRectF(0, 0, ButtonWidth + SideRoom, height));
        outer->setOuterRoom(right ? 0 : SideRoom, right ? SideRoom : 0);
        group->setPos(QPointF(right ? size().width() - group->geometry().width() : 0, 0));
    };
    place(m_left, false);
    place(m_right, true);
    update();
}

bool Frame::buttonsHovered() const
{
    for (const auto *group : {m_left, m_right}) {
        const auto buttons = group->buttons();
        if (std::any_of(buttons.begin(), buttons.end(), [](const auto *button) { return button->isHovered(); })) {
            return true;
        }
    }
    return false;
}

void Frame::buttonHoverChanged()
{
    for (const auto *group : {m_left, m_right}) {
        if (group) {
            update(group->geometry());
        }
    }
}

void Frame::updateShadow()
{
    if (isActive()) {
        if (!g_shadow) {
            g_shadow = makeShadow({{60, 18, .46}, {20, 5, .30}, {5, 1, .22}});
        }
        setShadow(g_shadow);
    } else {
        if (!g_shadowInactive) {
            g_shadowInactive = makeShadow({{44, 10, .32}, {12, 3, .22}});
        }
        setShadow(g_shadowInactive);
    }
}

void Frame::paint(QPainter *painter, const QRectF &repaintArea)
{
    const QRectF bar(0, 0, size().width(), borderTop());
    if (!hasBar() || !bar.intersects(repaintArea)) {
        return;
    }
    const ColorGroup group = isActive() ? ColorGroup::Active : ColorGroup::Inactive;
    const QColor base = window()->color(group, ColorRole::TitleBar);
    const bool dark = base.lightnessF() < 0.5f;
    const qreal r = settings()->isAlphaChannelSupported() ? radius() : 0;

    painter->save();
    painter->setRenderHint(QPainter::Antialiasing);

    // The bar. Its lower corners are the program's, unless the window is rolled up.
    QPainterPath shape;
    if (window()->isShaded()) {
        shape.addRoundedRect(bar, r, r);
    } else {
        shape.addRoundedRect(bar.adjusted(0, 0, 0, r), r, r);
        painter->setClipRect(bar, Qt::IntersectClip);
    }
    QLinearGradient light(0, 0, 0, bar.height());
    light.setColorAt(0, isActive() ? mix(base, Qt::white, dark ? .045 : .35) : base);
    light.setColorAt(1, base);
    painter->fillPath(shape, light);

    // The title, in the middle of the window where there is room for that
    const auto font = settings()->font();
    painter->setFont(font);
    const qreal before = (m_left->buttons().isEmpty() ? 0 : m_left->geometry().right()) + 12;
    const qreal after = (m_right->buttons().isEmpty() ? 0 : bar.width() - m_right->geometry().left()) + 12;
    const QFontMetricsF metrics(font);
    const qreal wanted = metrics.horizontalAdvance(window()->caption()) + 2;
    const qreal evenSides = std::max(before, after);
    QRectF area(evenSides, 0, bar.width() - 2 * evenSides, bar.height());
    if (wanted > area.width()) {
        area = QRectF(before, 0, std::max<qreal>(0, bar.width() - before - after), bar.height());
    }
    painter->setPen(window()->color(group, ColorRole::Foreground));
    painter->drawText(area, Qt::AlignCenter | Qt::TextSingleLine, metrics.elidedText(window()->caption(), Qt::ElideMiddle, area.width()));
    painter->restore();

    m_left->paint(painter, repaintArea);
    m_right->paint(painter, repaintArea);
}

// ---------------------------------------------------------------- the buttons

Button::Button(DecorationButtonType type, KDecoration3::Decoration *decoration, QObject *parent)
    : DecorationButton(type, decoration, parent)
    , m_frame(qobject_cast<Frame *>(decoration))
    , m_hover(new QVariantAnimation(this))
{
    m_hover->setStartValue(0.0);
    m_hover->setEndValue(1.0);
    m_hover->setDuration(110);
    m_hover->setEasingCurve(QEasingCurve::OutCubic);
    connect(m_hover, &QVariantAnimation::valueChanged, this, [this] { update(); });
    connect(this, &DecorationButton::hoveredChanged, this, [this](bool hovered) {
        m_hover->setDirection(hovered ? QAbstractAnimation::Forward : QAbstractAnimation::Backward);
        if (m_hover->state() != QAbstractAnimation::Running) {
            m_hover->start();
        }
        if (m_frame) {
            m_frame->buttonHoverChanged();
        }
    });
    setGeometry(QRectF(0, 0, ButtonWidth, TitleBarMin));
}

Button::Button(QObject *parent, const QVariantList &args)
    : Button(args.value(0).value<DecorationButtonType>(), args.value(1).value<KDecoration3::Decoration *>(), parent)
{
    m_alone = true;
}

// In a window that is not in use the buttons are quiet, until the mouse is on them
bool Button::isAwake() const
{
    return m_frame->isActive() || m_frame->buttonsHovered() || isHovered();
}

KDecoration3::DecorationButton *Button::create(DecorationButtonType type, KDecoration3::Decoration *decoration, QObject *parent)
{
    auto *frame = qobject_cast<Frame *>(decoration);
    if (!frame) {
        return nullptr;
    }
    auto *button = new Button(type, frame, parent);
    const auto w = frame->window();
    using Window = KDecoration3::DecoratedWindow;
    switch (type) {
    case DecorationButtonType::Close:
        button->setVisible(w->isCloseable());
        connect(w, &Window::closeableChanged, button, &Button::setVisible);
        break;
    case DecorationButtonType::Maximize:
        button->setVisible(w->isMaximizeable());
        connect(w, &Window::maximizeableChanged, button, &Button::setVisible);
        break;
    case DecorationButtonType::Minimize:
        button->setVisible(w->isMinimizeable());
        connect(w, &Window::minimizeableChanged, button, &Button::setVisible);
        break;
    case DecorationButtonType::ContextHelp:
        button->setVisible(w->providesContextHelp());
        connect(w, &Window::providesContextHelpChanged, button, &Button::setVisible);
        break;
    case DecorationButtonType::Shade:
        button->setVisible(w->isShadeable());
        connect(w, &Window::shadeableChanged, button, &Button::setVisible);
        break;
    case DecorationButtonType::Menu:
        connect(w, &Window::iconChanged, button, [button] { button->update(); });
        break;
    default:
        break;
    }
    connect(button, &DecorationButton::visibilityChanged, frame, [frame] { frame->layoutLater(); });
    return button;
}

void Button::setOuterRoom(qreal left, qreal right)
{
    m_roomLeft = left;
    m_roomRight = right;
}

QColor Button::beadColor() const
{
    switch (type()) {
    case DecorationButtonType::Close:
        return FirstLight;
    case DecorationButtonType::Maximize:
        return Blue;
    default:
        return Sky;
    }
}

void Button::paint(QPainter *painter, const QRectF &repaintArea)
{
    if (!m_frame || !isVisible() || !geometry().intersects(repaintArea)) {
        return;
    }
    const QRectF room = geometry().adjusted(m_roomLeft, 0, -m_roomRight, 0);
    const qreal grow = m_hover->state() == QAbstractAnimation::Running && !m_alone ? m_hover->currentValue().toReal() : (isHovered() ? 1 : 0);
    const qreal side = BeadSize + 2 * grow - (isPressed() ? 1 : 0);
    const qreal scale = decoration()->window()->scale();
    const QPointF centre(KDecoration3::snapToPixelGrid(room.center().x(), scale), KDecoration3::snapToPixelGrid(room.center().y(), scale));
    const QRectF bead(centre.x() - side / 2, centre.y() - side / 2, side, side);

    painter->save();
    painter->setRenderHint(QPainter::Antialiasing);
    if (m_alone) { // as large as the room it is given
        const qreal size = std::min(room.width(), room.height()) / AloneSize;
        painter->translate(centre);
        painter->scale(size, size);
        painter->translate(-centre);
    }
    if (type() == DecorationButtonType::Menu) {
        const QRectF icon(centre.x() - 8, centre.y() - 8, 16, 16);
        decoration()->window()->icon().paint(painter, icon.toRect());
    } else if (type() != DecorationButtonType::Spacer) {
        paintBead(painter, bead);
        paintSign(painter, bead);
    }
    painter->restore();
}

void Button::paintBead(QPainter *painter, const QRectF &bead) const
{
    QColor color = beadColor();
    painter->setPen(Qt::NoPen);
    if (!isEnabled() || !isAwake()) {
        const QColor text = decoration()->window()->color(ColorGroup::Inactive, ColorRole::Foreground);
        painter->setBrush(withAlpha(text, isEnabled() ? .26 : .14));
        painter->drawEllipse(bead);
        return;
    }
    if (isPressed()) {
        color = color.darker(122);
    }
    // Lit from above, like the sky at the horizon
    QLinearGradient light(bead.topLeft(), bead.bottomLeft());
    light.setColorAt(0, mix(color, Qt::white, .22));
    light.setColorAt(1, color);
    if (isHovered()) {
        painter->setBrush(withAlpha(color, .24));
        painter->drawEllipse(bead.adjusted(-3, -3, 3, 3));
    }
    painter->setBrush(light);
    painter->drawEllipse(bead);
}

void Button::paintSign(QPainter *painter, const QRectF &bead) const
{
    if (!isAwake()) {
        return;
    }
    // Always there, so the buttons never depend on colour alone; clearer with the mouse near
    const qreal strength = m_frame->buttonsHovered() || isHovered() ? .92 : .58;
    QPen pen(withAlpha(Ink, isEnabled() ? strength : .3), 1.5, Qt::SolidLine, Qt::RoundCap, Qt::RoundJoin);
    painter->setPen(pen);
    painter->setBrush(Qt::NoBrush);

    const QPointF c = bead.center();
    const qreal a = bead.width() * .2;
    const auto line = [&](qreal x1, qreal y1, qreal x2, qreal y2) {
        painter->drawLine(QPointF(c.x() + x1 * a, c.y() + y1 * a), QPointF(c.x() + x2 * a, c.y() + y2 * a));
    };
    switch (type()) {
    case DecorationButtonType::Close:
        line(-1, -1, 1, 1);
        line(-1, 1, 1, -1);
        break;
    case DecorationButtonType::Minimize:
        line(-1.15, 0, 1.15, 0);
        break;
    case DecorationButtonType::Maximize:
        if (isChecked()) { // fills the screen: back to its own size
            painter->drawRoundedRect(QRectF(c.x() - 1.15 * a, c.y() - .55 * a, 1.7 * a, 1.7 * a), .8, .8);
            painter->drawPolyline(QPolygonF({QPointF(c.x() - .35 * a, c.y() - 1.2 * a), QPointF(c.x() + 1.2 * a, c.y() - 1.2 * a), QPointF(c.x() + 1.2 * a, c.y() + .35 * a)}));
        } else {
            painter->drawRoundedRect(QRectF(c.x() - a, c.y() - a, 2 * a, 2 * a), 1.1, 1.1);
        }
        break;
    case DecorationButtonType::KeepAbove:
    case DecorationButtonType::Shade: {
        const qreal way = type() == DecorationButtonType::Shade && isChecked() ? -1 : 1;
        line(-1, .5 * way, 0, -.5 * way);
        line(0, -.5 * way, 1, .5 * way);
        break;
    }
    case DecorationButtonType::KeepBelow:
        line(-1, -.5, 0, .5);
        line(0, .5, 1, -.5);
        break;
    case DecorationButtonType::OnAllDesktops:
        painter->setBrush(pen.color());
        painter->setPen(Qt::NoPen);
        painter->drawEllipse(c, a * .8, a * .8);
        break;
    case DecorationButtonType::ApplicationMenu:
        line(-1.1, -.9, 1.1, -.9);
        line(-1.1, 0, 1.1, 0);
        line(-1.1, .9, 1.1, .9);
        break;
    case DecorationButtonType::ContextHelp: {
        QFont font = painter->font();
        font.setPixelSize(int(bead.height() * .72));
        font.setBold(true);
        painter->setFont(font);
        painter->drawText(bead, Qt::AlignCenter, QStringLiteral("?"));
        break;
    }
    default:
        painter->setBrush(pen.color());
        painter->setPen(Qt::NoPen);
        painter->drawEllipse(c, a * .5, a * .5);
        break;
    }
    if (isChecked() && type() != DecorationButtonType::Maximize) {
        painter->setPen(QPen(withAlpha(Ink, .55), 1));
        painter->setBrush(Qt::NoBrush);
        painter->drawEllipse(bead.adjusted(1.2, 1.2, -1.2, -1.2));
    }
}

}

#include "frame.moc"
#include "moc_frame.cpp"
