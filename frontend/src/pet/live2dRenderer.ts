import type { Live2DParams, PetParticle } from './live2dModel';

/**
 * High-DPI Cel-Shaded Japanese Anime Live2D Layered Renderer
 * Character: 小咲 (Saki) — Junior High School Girl in Classic Navy Sailor Uniform
 *
 * Canvas logical coordinate space: 216 x 170 (character height ~138px, compact & crisp).
 */

const PALETTE = {
  outline: '#2b2438',
  skinBase: '#fff0e6',
  skinShadow: '#f5d2c0',
  skinBlush: '#ff8da1',
  hairDark: '#232847',
  hairMid: '#313a66',
  hairLight: '#5867a8',
  hairSpec: '#b6c5ff',
  eyeTop: '#242b62',
  eyeMid: '#4c59b8',
  eyeBot: '#8b99ff',
  eyeGlow: '#d7e0ff',
  blouse: '#fafbff',
  blouseShadow: '#e2e8f5',
  navy: '#253159',
  navyDark: '#192240',
  navyHighlight: '#3b4d82',
  ribbon: '#e13b5c',
  ribbonDark: '#b32443',
  ribbonLight: '#ff6f8c',
  sock: '#f8fafc',
  sockShadow: '#dbe3f0',
  shoe: '#4f332c',
  shoeHighlight: '#7a5146',
  pinGold: '#fbbf24',
  notebookCover: '#fef3c7',
  notebookBorder: '#d97706',
};

function drawStar4(
  ctx: CanvasRenderingContext2D,
  cx: number,
  cy: number,
  outerR: number,
  innerR: number,
  color: string,
): void {
  ctx.save();
  ctx.fillStyle = color;
  ctx.beginPath();
  for (let i = 0; i < 8; i++) {
    const r = i % 2 === 0 ? outerR : innerR;
    const a = (i * Math.PI) / 4;
    const x = cx + Math.cos(a) * r;
    const y = cy + Math.sin(a) * r;
    if (i === 0) ctx.moveTo(x, y);
    else ctx.lineTo(x, y);
  }
  ctx.closePath();
  ctx.fill();
  ctx.restore();
}

function drawLeg(
  ctx: CanvasRenderingContext2D,
  hipX: number,
  hipY: number,
  angle: number,
  isBack: boolean,
): void {
  ctx.save();
  ctx.translate(hipX, hipY);
  ctx.rotate(angle);

  // Thigh
  ctx.fillStyle = isBack ? PALETTE.skinShadow : PALETTE.skinBase;
  ctx.strokeStyle = PALETTE.outline;
  ctx.lineWidth = 1.45;
  ctx.beginPath();
  ctx.roundRect(-5.2, 0, 10.4, 15, 4);
  ctx.fill();
  ctx.stroke();

  // White knee-high sock
  ctx.fillStyle = isBack ? PALETTE.sockShadow : PALETTE.sock;
  ctx.beginPath();
  ctx.roundRect(-4.6, 13, 9.2, 17, 3.2);
  ctx.fill();
  ctx.stroke();

  // Subtle top navy stripe on sock
  ctx.strokeStyle = PALETTE.navy;
  ctx.lineWidth = 1.1;
  ctx.beginPath();
  ctx.moveTo(-4.1, 15.5);
  ctx.lineTo(4.1, 15.5);
  ctx.stroke();

  // School loafer shoe
  ctx.fillStyle = PALETTE.shoe;
  ctx.strokeStyle = PALETTE.outline;
  ctx.lineWidth = 1.45;
  ctx.beginPath();
  ctx.moveTo(-5.2, 29);
  ctx.quadraticCurveTo(-5.5, 35.5, -1, 35.8);
  ctx.lineTo(6.8, 35.8);
  ctx.quadraticCurveTo(8.5, 35.2, 7.6, 31.8);
  ctx.quadraticCurveTo(5.8, 29.2, 3.8, 29);
  ctx.closePath();
  ctx.fill();
  ctx.stroke();

  // Loafer strap highlight
  ctx.fillStyle = PALETTE.shoeHighlight;
  ctx.beginPath();
  ctx.ellipse(1.5, 31.5, 3.2, 1.1, 0, 0, Math.PI * 2);
  ctx.fill();

  ctx.restore();
}

function drawArm(
  ctx: CanvasRenderingContext2D,
  shoulderX: number,
  shoulderY: number,
  side: -1 | 1,
  armLift: number,
  elbowBend: number,
): void {
  ctx.save();
  ctx.translate(shoulderX, shoulderY);

  // Base downward hang is slightly angled outward; armLift raises upward
  const upperAngle = side * (0.34 - armLift * 1.45);
  ctx.rotate(upperAngle);

  // Short sailor sleeve + cuff
  ctx.fillStyle = PALETTE.blouse;
  ctx.strokeStyle = PALETTE.outline;
  ctx.lineWidth = 1.4;
  ctx.beginPath();
  ctx.roundRect(-4.4, -1, 8.8, 12.5, 4);
  ctx.fill();
  ctx.stroke();

  // Navy sailor sleeve cuff with crisp white stripe
  ctx.fillStyle = PALETTE.navy;
  ctx.beginPath();
  ctx.roundRect(-4.3, 8.5, 8.6, 4.2, 1.5);
  ctx.fill();
  ctx.stroke();
  ctx.strokeStyle = '#ffffff';
  ctx.lineWidth = 0.9;
  ctx.beginPath();
  ctx.moveTo(-3.4, 10.6);
  ctx.lineTo(3.4, 10.6);
  ctx.stroke();

  // Forearm pivot at elbow
  ctx.translate(0, 12.2);
  const foreAngle = -side * (0.18 + elbowBend * 1.15);
  ctx.rotate(foreAngle);

  ctx.fillStyle = PALETTE.skinBase;
  ctx.strokeStyle = PALETTE.outline;
  ctx.lineWidth = 1.35;
  ctx.beginPath();
  ctx.roundRect(-3.1, 0, 6.2, 13.5, 3);
  ctx.fill();
  ctx.stroke();

  // Cute anime hand
  ctx.beginPath();
  ctx.arc(0, 14.2, 3.6, 0, Math.PI * 2);
  ctx.fill();
  ctx.stroke();

  ctx.restore();
}

function drawAnimeEye(
  ctx: CanvasRenderingContext2D,
  cx: number,
  cy: number,
  side: -1 | 1,
  open: number,
  smile: number,
  star: number,
  ballX: number,
  ballY: number,
): void {
  ctx.save();
  ctx.translate(cx, cy);

  // Happy crescent eye (^ ^)
  if (smile > 0.65) {
    ctx.strokeStyle = PALETTE.outline;
    ctx.lineWidth = 2.4;
    ctx.lineCap = 'round';
    ctx.beginPath();
    ctx.arc(0, 2.2, 6.8, Math.PI * 1.14, Math.PI * 1.86);
    ctx.stroke();
    // Tiny cute outer eyelash flick
    ctx.lineWidth = 1.5;
    ctx.beginPath();
    ctx.moveTo(side * 6.2, -0.5);
    ctx.lineTo(side * 8.2, -2.0);
    ctx.stroke();
    ctx.restore();
    return;
  }

  const h = Math.max(0.6, 13.4 * open);
  const w = 12.2;

  if (open < 0.14) {
    // Closed blink line
    ctx.strokeStyle = PALETTE.outline;
    ctx.lineWidth = 2.1;
    ctx.lineCap = 'round';
    ctx.beginPath();
    ctx.moveTo(-w * 0.52, 0.8);
    ctx.quadraticCurveTo(0, 2.6, w * 0.52, 0.4);
    ctx.stroke();
    ctx.restore();
    return;
  }

  // Sclera clip shape
  ctx.save();
  ctx.beginPath();
  ctx.ellipse(0, 0, w * 0.5, h * 0.52, 0, 0, Math.PI * 2);
  ctx.clip();

  // White sclera with gentle top shadow
  ctx.fillStyle = '#ffffff';
  ctx.fillRect(-w, -h, w * 2, h * 2);
  ctx.fillStyle = 'rgba(180, 192, 232, 0.35)';
  ctx.fillRect(-w, -h * 0.55, w * 2, h * 0.32);

  // Iris shifted by gaze
  const gx = ballX * 2.2;
  const gy = ballY * 1.6;
  const irisGrad = ctx.createLinearGradient(gx, gy - 6, gx, gy + 6.5);
  irisGrad.addColorStop(0, PALETTE.eyeTop);
  irisGrad.addColorStop(0.52, PALETTE.eyeMid);
  irisGrad.addColorStop(1, PALETTE.eyeBot);

  ctx.fillStyle = irisGrad;
  ctx.beginPath();
  ctx.ellipse(gx, gy + 0.5, 4.7, 5.8, 0, 0, Math.PI * 2);
  ctx.fill();

  // Lower luminous anime crescent glow inside iris
  ctx.fillStyle = PALETTE.eyeGlow;
  ctx.globalAlpha = 0.72;
  ctx.beginPath();
  ctx.ellipse(gx, gy + 4.1, 3.0, 1.6, 0, 0, Math.PI * 2);
  ctx.fill();
  ctx.globalAlpha = 1;

  // Deep pupil
  ctx.fillStyle = '#181938';
  ctx.beginPath();
  ctx.ellipse(gx, gy + 0.3, 2.2, 2.7, 0, 0, Math.PI * 2);
  ctx.fill();

  // Optional golden star highlight (Lv.9 starry / Lv.10 concert)
  if (star > 0.15) {
    ctx.globalAlpha = Math.min(1, star);
    drawStar4(ctx, gx, gy + 0.5, 3.9, 1.3, '#fde047');
    ctx.globalAlpha = 1;
  }

  // Glossy anime double catchlights
  ctx.fillStyle = '#ffffff';
  ctx.beginPath();
  ctx.arc(gx - 2.1, gy - 2.3, 1.85, 0, Math.PI * 2);
  ctx.fill();
  ctx.beginPath();
  ctx.arc(gx + 2.0, gy + 2.5, 0.95, 0, Math.PI * 2);
  ctx.fill();

  ctx.restore();

  // Thick curled upper anime eyelash
  ctx.strokeStyle = PALETTE.outline;
  ctx.lineWidth = 2.4;
  ctx.lineCap = 'round';
  ctx.beginPath();
  ctx.moveTo(-w * 0.54, -h * 0.12);
  ctx.quadraticCurveTo(0, -h * 0.64, w * 0.54, -h * 0.08);
  ctx.stroke();

  // Outer lash wing
  ctx.lineWidth = 1.6;
  ctx.beginPath();
  ctx.moveTo(side * w * 0.48, -h * 0.14);
  ctx.lineTo(side * (w * 0.63), -h * 0.32);
  ctx.stroke();

  // Soft lower lash hint
  ctx.lineWidth = 1.05;
  ctx.globalAlpha = 0.6;
  ctx.beginPath();
  ctx.moveTo(-w * 0.28, h * 0.47);
  ctx.quadraticCurveTo(0, h * 0.55, w * 0.28, h * 0.47);
  ctx.stroke();
  ctx.globalAlpha = 1;

  ctx.restore();
}

function drawParticle(ctx: CanvasRenderingContext2D, pt: PetParticle): void {
  const progress = pt.life / pt.maxLife;
  const alpha = progress < 0.2 ? progress / 0.2 : Math.max(0, 1 - (progress - 0.2) / 0.8);
  ctx.save();
  ctx.globalAlpha = alpha;
  ctx.translate(pt.x, pt.y);
  ctx.rotate(pt.rot);
  ctx.fillStyle = pt.color;

  if (pt.kind === 'sparkle' || pt.kind === 'star') {
    drawStar4(ctx, 0, 0, pt.size * 0.72, pt.size * 0.26, pt.color);
  } else if (pt.kind === 'heart') {
    const s = pt.size * 0.45;
    ctx.beginPath();
    ctx.moveTo(0, s * 0.9);
    ctx.bezierCurveTo(-s * 1.4, -s * 0.1, -s * 0.9, -s * 1.2, 0, -s * 0.35);
    ctx.bezierCurveTo(s * 0.9, -s * 1.2, s * 1.4, -s * 0.1, 0, s * 0.9);
    ctx.fill();
  } else if (pt.kind === 'note') {
    ctx.font = `700 ${Math.round(pt.size * 1.35)}px sans-serif`;
    ctx.textAlign = 'center';
    ctx.textBaseline = 'middle';
    ctx.fillText('♪', 0, 0);
  } else if (pt.kind === 'zzz') {
    ctx.font = `700 ${Math.round(pt.size * 1.25)}px sans-serif`;
    ctx.textAlign = 'center';
    ctx.textBaseline = 'middle';
    ctx.fillText('Z', 0, 0);
  }

  ctx.restore();
}

export function renderLive2DPet(
  ctx: CanvasRenderingContext2D,
  width: number,
  height: number,
  p: Live2DParams,
  particles: PetParticle[],
  level: number,
): void {
  ctx.clearRect(0, 0, width, height);

  const cx = width * 0.5;
  const groundY = height - 10;
  const hop = p.ParamHopY;
  const breathY = -p.ParamBreath * 1.6;

  // Spin foreshortening scale (360-degree twirl)
  const spinCos = p.ParamSpinPhase > 0 ? Math.cos(p.ParamSpinPhase * Math.PI * 2) : 1;
  const facingSign = p.PhysFacing >= 0 ? 1 : -1;
  const facingScale = Math.abs(p.PhysFacing) < 0.15 ? 0.15 * facingSign : p.PhysFacing;
  const scaleX = facingScale * (Math.abs(spinCos) < 0.16 ? 0.16 * (spinCos >= 0 ? 1 : -1) : spinCos);

  // 1. Soft translucent ground contact shadow (shrinks when jumping/dragged)
  const shadowScale = Math.max(0.35, 1 - hop / 32);
  ctx.save();
  ctx.fillStyle = 'rgba(20, 24, 48, 0.22)';
  ctx.beginPath();
  ctx.ellipse(cx, groundY + 1, 27 * shadowScale, 5.2 * shadowScale, 0, 0, Math.PI * 2);
  ctx.fill();
  ctx.restore();

  // Lv.10 subtle radiant halo behind character during concert/starry
  if (level >= 10 && p.ParamEyeStar > 0.3) {
    ctx.save();
    const glow = ctx.createRadialGradient(cx, groundY - 72 - hop, 8, cx, groundY - 72 - hop, 68);
    glow.addColorStop(0, 'rgba(253, 224, 71, 0.28)');
    glow.addColorStop(0.6, 'rgba(244, 114, 182, 0.14)');
    glow.addColorStop(1, 'rgba(244, 114, 182, 0)');
    ctx.fillStyle = glow;
    ctx.beginPath();
    ctx.arc(cx, groundY - 72 - hop, 68, 0, Math.PI * 2);
    ctx.fill();
    ctx.restore();
  }

  // Main rigged character transform
  ctx.save();
  ctx.translate(cx, groundY - hop);
  ctx.scale(scaleX, 1);

  const bodyTiltRad = (p.ParamBodyAngleZ * Math.PI) / 180;
  const bodyShiftX = p.ParamBodyAngleX * 0.35;

  // 2. Back hair layer + twin low side-ponytails (attached to head motion + spring physics!)
  const headBaseX = bodyShiftX + p.ParamAngleX * 0.14;
  const headBaseY = -96 + breathY + p.ParamAngleY * 0.12;
  const headTiltRad = ((p.ParamAngleZ + p.ParamBodyAngleZ * 0.4) * Math.PI) / 180;

  ctx.save();
  ctx.translate(headBaseX, headBaseY);
  ctx.rotate(headTiltRad);

  // Twin low anime side-tails with crimson ribbons
  const drawSideTail = (side: -1 | 1, sway: number) => {
    ctx.save();
    ctx.translate(side * 25, 11);
    ctx.rotate(side * 0.16 + sway * 0.42);
    // Hair ribbon tie
    ctx.fillStyle = PALETTE.ribbon;
    ctx.strokeStyle = PALETTE.outline;
    ctx.lineWidth = 1.25;
    ctx.beginPath();
    ctx.ellipse(side * 2, -1, 4.8, 3.1, side * 0.3, 0, Math.PI * 2);
    ctx.fill();
    ctx.stroke();

    // Flowing anime hair lock
    const grad = ctx.createLinearGradient(0, 0, side * 10, 38);
    grad.addColorStop(0, PALETTE.hairMid);
    grad.addColorStop(1, PALETTE.hairDark);
    ctx.fillStyle = grad;
    ctx.strokeStyle = PALETTE.outline;
    ctx.lineWidth = 1.5;
    ctx.beginPath();
    ctx.moveTo(-4, 1);
    ctx.quadraticCurveTo(side * 12, 16, side * 7, 36);
    ctx.quadraticCurveTo(side * 2, 41, side * -3, 33);
    ctx.quadraticCurveTo(side * 1, 20, -4, 1);
    ctx.closePath();
    ctx.fill();
    ctx.stroke();
    ctx.restore();
  };

  drawSideTail(-1, p.PhysHairSideL);
  drawSideTail(1, p.PhysHairSideR);

  // Back hair crown volume
  ctx.fillStyle = PALETTE.hairDark;
  ctx.strokeStyle = PALETTE.outline;
  ctx.lineWidth = 1.65;
  ctx.beginPath();
  ctx.ellipse(0, -1, 31.5, 29.5, 0, 0, Math.PI * 2);
  ctx.fill();
  ctx.stroke();
  ctx.restore();

  // 3. Legs (articulated hip pivots)
  drawLeg(ctx, bodyShiftX - 8.5, -36, p.ParamLegL * 0.48, true);
  drawLeg(ctx, bodyShiftX + 8.5, -36, p.ParamLegR * 0.48, false);

  // 4. Torso + Sailor Uniform + Pleated Skirt
  ctx.save();
  ctx.translate(bodyShiftX, -52 + breathY);
  ctx.rotate(bodyTiltRad);

  // Back arm (left)
  drawArm(ctx, -14.5, -18, -1, p.ParamArmL, p.ParamElbowL);

  // Pleated navy sailor skirt with spring physics flare
  const flare = Math.max(-0.2, p.PhysSkirt) * 6.5;
  const skirtSway = p.PhysSkirt * 4.5;
  const skirtGrad = ctx.createLinearGradient(0, -1, 0, 23);
  skirtGrad.addColorStop(0, PALETTE.navy);
  skirtGrad.addColorStop(1, PALETTE.navyDark);
  ctx.fillStyle = skirtGrad;
  ctx.strokeStyle = PALETTE.outline;
  ctx.lineWidth = 1.55;
  ctx.beginPath();
  ctx.moveTo(-13.5, 0);
  ctx.lineTo(13.5, 0);
  ctx.quadraticCurveTo(20 + flare, 11, 23.5 + flare + skirtSway * 0.35, 21.5);
  ctx.quadraticCurveTo(0 + skirtSway * 0.2, 24.5, -23.5 - flare + skirtSway * 0.35, 21.5);
  ctx.quadraticCurveTo(-20 - flare, 11, -13.5, 0);
  ctx.closePath();
  ctx.fill();
  ctx.stroke();

  // Crisp skirt pleat lines & subtle white hem accent
  ctx.strokeStyle = PALETTE.navyHighlight;
  ctx.lineWidth = 1.05;
  for (const px of [-11, -4, 4, 11]) {
    ctx.beginPath();
    ctx.moveTo(px * 0.72, 2);
    ctx.lineTo(px * 1.38 + skirtSway * 0.25, 21);
    ctx.stroke();
  }
  ctx.strokeStyle = 'rgba(255,255,255,0.65)';
  ctx.lineWidth = 0.9;
  ctx.beginPath();
  ctx.moveTo(-20.5 - flare * 0.8 + skirtSway * 0.3, 19.2);
  ctx.quadraticCurveTo(skirtSway * 0.2, 22.1, 20.5 + flare * 0.8 + skirtSway * 0.3, 19.2);
  ctx.stroke();

  // Crisp white sailor blouse torso
  const blouseGrad = ctx.createLinearGradient(0, -23, 0, 3);
  blouseGrad.addColorStop(0, PALETTE.blouse);
  blouseGrad.addColorStop(1, PALETTE.blouseShadow);
  ctx.fillStyle = blouseGrad;
  ctx.strokeStyle = PALETTE.outline;
  ctx.lineWidth = 1.5;
  ctx.beginPath();
  ctx.moveTo(-13.5, -21);
  ctx.lineTo(13.5, -21);
  ctx.lineTo(14.5, 1.5);
  ctx.quadraticCurveTo(0, 3.8, -14.5, 1.5);
  ctx.closePath();
  ctx.fill();
  ctx.stroke();

  // Classic Navy Sailor Collar (V-shape)
  ctx.fillStyle = PALETTE.navy;
  ctx.beginPath();
  ctx.moveTo(-14.5, -21.5);
  ctx.lineTo(0, -9.5);
  ctx.lineTo(14.5, -21.5);
  ctx.lineTo(11.5, -23.5);
  ctx.lineTo(0, -15.5);
  ctx.lineTo(-11.5, -23.5);
  ctx.closePath();
  ctx.fill();
  ctx.stroke();

  // Twin crisp white sailor collar stripes
  ctx.strokeStyle = '#ffffff';
  ctx.lineWidth = 1.05;
  ctx.beginPath();
  ctx.moveTo(-12.5, -20.2);
  ctx.lineTo(0, -11.4);
  ctx.lineTo(12.5, -20.2);
  ctx.stroke();

  // Crimson tied sailor ribbon bow with spring-animated tails
  const ribSway = p.PhysRibbon * 3.8;
  ctx.save();
  ctx.translate(0, -12.2);
  // Ribbon tails
  ctx.fillStyle = PALETTE.ribbonDark;
  ctx.strokeStyle = PALETTE.outline;
  ctx.lineWidth = 1.2;
  ctx.beginPath();
  ctx.moveTo(-2, 1);
  ctx.lineTo(-7.2 + ribSway, 11.5);
  ctx.lineTo(-2.2 + ribSway * 0.8, 10.2);
  ctx.closePath();
  ctx.fill();
  ctx.stroke();

  ctx.beginPath();
  ctx.moveTo(2, 1);
  ctx.lineTo(7.2 + ribSway, 11.5);
  ctx.lineTo(2.2 + ribSway * 0.8, 10.2);
  ctx.closePath();
  ctx.fill();
  ctx.stroke();

  // Bow loops
  ctx.fillStyle = PALETTE.ribbon;
  ctx.beginPath();
  ctx.ellipse(-5.4, 0.5, 5.2, 3.2, -0.25, 0, Math.PI * 2);
  ctx.ellipse(5.4, 0.5, 5.2, 3.2, 0.25, 0, Math.PI * 2);
  ctx.fill();
  ctx.stroke();

  // Bow center knot
  ctx.fillStyle = PALETTE.ribbonLight;
  ctx.beginPath();
  ctx.roundRect(-2.6, -2.2, 5.2, 4.6, 1.8);
  ctx.fill();
  ctx.stroke();
  ctx.restore();

  // Front arm (right)
  drawArm(ctx, 14.5, -18, 1, p.ParamArmR, p.ParamElbowR);

  // Optional mini vocabulary notebook prop (Lv.4 study animation)
  if (p.ParamNotebook > 0.08) {
    ctx.save();
    ctx.globalAlpha = Math.min(1, p.ParamNotebook);
    ctx.translate(0, -10 + (1 - p.ParamNotebook) * 8);
    ctx.rotate(Math.sin(p.ParamBreath * Math.PI) * 0.05);
    // Open two-page mini vocab book
    ctx.fillStyle = PALETTE.notebookCover;
    ctx.strokeStyle = PALETTE.notebookBorder;
    ctx.lineWidth = 1.35;
    ctx.beginPath();
    ctx.roundRect(-14, -7, 13.8, 15, 2);
    ctx.roundRect(0.2, -7, 13.8, 15, 2);
    ctx.fill();
    ctx.stroke();
    // Little text lines
    ctx.strokeStyle = '#92400e';
    ctx.lineWidth = 0.9;
    for (const ly of [-3.2, 0.2, 3.6]) {
      ctx.beginPath();
      ctx.moveTo(-11, ly);
      ctx.lineTo(-3, ly);
      ctx.moveTo(3, ly);
      ctx.lineTo(11, ly);
      ctx.stroke();
    }
    ctx.restore();
  }

  ctx.restore(); // end torso

  // 5. Neck
  ctx.save();
  ctx.translate(bodyShiftX, -75 + breathY);
  ctx.fillStyle = PALETTE.skinBase;
  ctx.strokeStyle = PALETTE.outline;
  ctx.lineWidth = 1.3;
  ctx.beginPath();
  ctx.roundRect(-4.2, -5, 8.4, 9.5, 3);
  ctx.fill();
  ctx.stroke();
  // Chin cast shadow on neck
  ctx.fillStyle = PALETTE.skinShadow;
  ctx.beginPath();
  ctx.ellipse(0, -2.8, 4.1, 2.3, 0, 0, Math.PI * 2);
  ctx.fill();
  ctx.restore();

  // 6. Anime Head + Face + Live2D Parallax Facial Features
  ctx.save();
  ctx.translate(headBaseX, headBaseY);
  ctx.rotate(headTiltRad);

  const px = p.ParamAngleX * 0.24; // face feature X parallax
  const py = -p.ParamAngleY * 0.16; // face feature Y parallax

  // Ears
  ctx.fillStyle = PALETTE.skinBase;
  ctx.strokeStyle = PALETTE.outline;
  ctx.lineWidth = 1.35;
  ctx.beginPath();
  ctx.ellipse(-25.5 - px * 0.2, 4, 3.6, 5.2, -0.15, 0, Math.PI * 2);
  ctx.ellipse(25.5 - px * 0.2, 4, 3.6, 5.2, 0.15, 0, Math.PI * 2);
  ctx.fill();
  ctx.stroke();

  // Head contour (classic anime soft pointed chin)
  ctx.fillStyle = PALETTE.skinBase;
  ctx.strokeStyle = PALETTE.outline;
  ctx.lineWidth = 1.65;
  ctx.beginPath();
  ctx.moveTo(-25.5, -4);
  ctx.bezierCurveTo(-26, -24, 26, -24, 25.5, -4);
  ctx.bezierCurveTo(25, 13.5, 12.5, 22.8, 0, 24.4);
  ctx.bezierCurveTo(-12.5, 22.8, -25, 13.5, -25.5, -4);
  ctx.closePath();
  ctx.fill();
  ctx.stroke();

  // Soft anime cheek blush
  if (p.ParamCheek > 0.05) {
    ctx.save();
    ctx.fillStyle = PALETTE.skinBlush;
    ctx.globalAlpha = Math.min(0.75, p.ParamCheek * 0.65);
    ctx.beginPath();
    ctx.ellipse(-13.8 + px, 9.2 + py, 5.8, 3.0, 0, 0, Math.PI * 2);
    ctx.ellipse(13.8 + px, 9.2 + py, 5.8, 3.0, 0, 0, Math.PI * 2);
    ctx.fill();
    // Cute anime blush hatch strokes when shy/excited
    if (p.ParamCheek > 0.52) {
      ctx.strokeStyle = '#f43f5e';
      ctx.lineWidth = 0.95;
      ctx.globalAlpha = (p.ParamCheek - 0.45) * 0.85;
      for (const side of [-1, 1]) {
        const bx = side * 13.8 + px;
        const by = 9.2 + py;
        for (const dx of [-2.4, 0, 2.4]) {
          ctx.beginPath();
          ctx.moveTo(bx + dx - 1, by + 1.4);
          ctx.lineTo(bx + dx + 1, by - 1.4);
          ctx.stroke();
        }
      }
    }
    ctx.restore();
  }

  // Expressive anime eyes
  drawAnimeEye(
    ctx,
    -11.2 + px,
    2.4 + py,
    -1,
    p.ParamEyeLOpen,
    p.ParamEyeSmile,
    p.ParamEyeStar,
    p.ParamEyeBallX,
    p.ParamEyeBallY,
  );
  drawAnimeEye(
    ctx,
    11.2 + px,
    2.4 + py,
    1,
    p.ParamEyeROpen,
    p.ParamEyeSmile,
    p.ParamEyeStar,
    p.ParamEyeBallX,
    p.ParamEyeBallY,
  );

  // Delicate anime nose dot
  ctx.fillStyle = '#d9a490';
  ctx.beginPath();
  ctx.arc(px * 1.15, 8.2 + py, 1.05, 0, Math.PI * 2);
  ctx.fill();

  // Animated lip-sync mouth
  ctx.save();
  ctx.translate(px, 14.2 + py);
  const openY = p.ParamMouthOpenY;
  const form = p.ParamMouthForm;
  if (openY > 0.14) {
    const mw = form < -0.2 ? 3.4 : 4.8 + form * 1.6;
    const mh = 2.0 + openY * 5.2;
    ctx.fillStyle = '#d9536f';
    ctx.strokeStyle = PALETTE.outline;
    ctx.lineWidth = 1.3;
    ctx.beginPath();
    if (form < -0.2) {
      ctx.ellipse(0, 0.5, mw, mh * 0.72, 0, 0, Math.PI * 2);
    } else {
      ctx.moveTo(-mw, -0.6);
      ctx.quadraticCurveTo(0, -1.2, mw, -0.6);
      ctx.quadraticCurveTo(mw * 0.85, mh, 0, mh);
      ctx.quadraticCurveTo(-mw * 0.85, mh, -mw, -0.6);
    }
    ctx.fill();
    ctx.stroke();
    // Cute inner tongue highlight
    if (mh > 3.5) {
      ctx.fillStyle = '#ff9bb0';
      ctx.beginPath();
      ctx.ellipse(0, mh * 0.55, mw * 0.55, mh * 0.28, 0, 0, Math.PI * 2);
      ctx.fill();
    }
  } else {
    ctx.strokeStyle = PALETTE.outline;
    ctx.lineWidth = 1.5;
    ctx.lineCap = 'round';
    ctx.beginPath();
    if (form >= 0.65) {
      // Cheerful anime smile
      ctx.moveTo(-4.8, -0.4);
      ctx.quadraticCurveTo(0, 3.2, 4.8, -0.4);
    } else if (form <= -0.1) {
      // Cute shy wave mouth
      ctx.moveTo(-3.6, 0.8);
      ctx.quadraticCurveTo(-1.8, -0.6, 0, 0.7);
      ctx.quadraticCurveTo(1.8, 1.9, 3.6, 0.4);
    } else {
      ctx.moveTo(-3.8, 0);
      ctx.quadraticCurveTo(0, 2.0, 3.8, 0);
    }
    ctx.stroke();
  }
  ctx.restore();

  // Eyebrows (drawn lightly over hair-line edge for crisp anime expressiveness)
  ctx.strokeStyle = PALETTE.hairDark;
  ctx.lineWidth = 1.65;
  ctx.lineCap = 'round';
  const blY = -7.6 + py - p.ParamBrowLY * 2.2;
  const brY = -7.6 + py - p.ParamBrowRY * 2.2;
  ctx.beginPath();
  ctx.moveTo(-16.5 + px, blY + 0.8);
  ctx.quadraticCurveTo(-11.2 + px, blY - 1.3, -6.4 + px, blY + 0.4);
  ctx.moveTo(6.4 + px, brY + 0.4);
  ctx.quadraticCurveTo(11.2 + px, brY - 1.3, 16.5 + px, brY + 0.8);
  ctx.stroke();

  // 7. Front bangs & side framing locks (with Live2D spring sway!)
  const bangSway = p.PhysHairFront * 3.8;
  const hairGrad = ctx.createLinearGradient(0, -30, 0, 12);
  hairGrad.addColorStop(0, PALETTE.hairMid);
  hairGrad.addColorStop(0.55, PALETTE.hairDark);
  hairGrad.addColorStop(1, '#1b1f3a');

  ctx.fillStyle = hairGrad;
  ctx.strokeStyle = PALETTE.outline;
  ctx.lineWidth = 1.55;

  // Main bangs crown + spiky layered anime fringe
  ctx.beginPath();
  ctx.moveTo(-29.5, -2);
  ctx.bezierCurveTo(-31, -24, -14, -32.5, 0, -32.5);
  ctx.bezierCurveTo(14, -32.5, 31, -24, 29.5, -2);
  // Right cheek-framing side lock
  ctx.quadraticCurveTo(28.5, 13, 24.5 + p.PhysHairSideR * 2.4, 22.5);
  ctx.quadraticCurveTo(20.5 + p.PhysHairSideR * 1.4, 14, 21.8, -1);
  // Right bangs spikes
  ctx.lineTo(15.2 + bangSway * 0.8, -4.5);
  ctx.lineTo(11.6 + bangSway, -13.5);
  ctx.lineTo(6.2 + bangSway, -3.2);
  ctx.lineTo(1.2 + bangSway * 0.9, -12.5);
  ctx.lineTo(-4.8 + bangSway, -2.8);
  ctx.lineTo(-10.5 + bangSway, -13.2);
  ctx.lineTo(-15.6 + bangSway * 0.8, -4.2);
  ctx.lineTo(-21.8, -1);
  // Left cheek-framing side lock
  ctx.quadraticCurveTo(-20.5 + p.PhysHairSideL * 1.4, 14, -24.5 + p.PhysHairSideL * 2.4, 22.5);
  ctx.quadraticCurveTo(-28.5, 13, -29.5, -2);
  ctx.closePath();
  ctx.fill();
  ctx.stroke();

  // Anime angel-ring glossy specular highlight across hair crown
  ctx.save();
  ctx.strokeStyle = PALETTE.hairSpec;
  ctx.globalAlpha = 0.52;
  ctx.lineWidth = 2.6;
  ctx.lineCap = 'round';
  ctx.beginPath();
  ctx.moveTo(-18.5, -17.5);
  ctx.quadraticCurveTo(-9, -22.5, -2.5, -18.5);
  ctx.moveTo(4.2, -19.2);
  ctx.quadraticCurveTo(11.5, -22.2, 18.2, -17.2);
  ctx.stroke();
  ctx.restore();

  // Cute twin golden hairpins on left bangs
  ctx.save();
  ctx.translate(-17.5 + bangSway * 0.3, -11.8);
  ctx.rotate(-0.32);
  ctx.fillStyle = PALETTE.pinGold;
  ctx.strokeStyle = PALETTE.outline;
  ctx.lineWidth = 0.95;
  ctx.beginPath();
  ctx.roundRect(-4.5, -1.6, 8.2, 2.3, 1.1);
  ctx.fill();
  ctx.stroke();
  drawStar4(ctx, 4.4, -0.5, 3.2, 1.2, '#fde047');
  ctx.restore();

  // Expressive bouncy Ahoge (anime antenna curl on top of head!)
  ctx.save();
  ctx.translate(1.5, -31.5);
  ctx.rotate(p.ParamAhogeBounce * 0.42);
  ctx.fillStyle = PALETTE.hairMid;
  ctx.strokeStyle = PALETTE.outline;
  ctx.lineWidth = 1.45;
  ctx.beginPath();
  ctx.moveTo(-2, 1);
  ctx.bezierCurveTo(-5, -10, 6, -15, 11, -8);
  ctx.bezierCurveTo(6, -10, 1, -5, 2.2, 1);
  ctx.closePath();
  ctx.fill();
  ctx.stroke();
  ctx.restore();

  ctx.restore(); // end head
  ctx.restore(); // end main character transform

  // 8. Ambient anime particles (stars, musical notes, hearts, zzz)
  for (const pt of particles) {
    drawParticle(ctx, pt);
  }
}
