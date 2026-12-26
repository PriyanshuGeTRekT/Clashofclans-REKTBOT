"""Translate local 2.1.27 selectors once into the upstream 2.1.32 settings.

Called before defaults are filled. Empty positive allow-lists must never become
upstream's 'empty means everything'. No account names or credentials are changed.
"""
def migrate(config):
    cfg=dict(config)
    def number(key,default,low,high):
        import math
        try:
            value=float(cfg.get(key,default))
            return max(low,min(high,int(value))) if math.isfinite(value) else default
        except (TypeError,ValueError,OverflowError):return default
    if cfg.get('STAGED_ATTACK_ENABLED',False):
        if 'WAVES_ENABLED' not in cfg:
            cfg.update(WAVES_ENABLED=True,
                       WAVES_COUNT=number('STAGED_WAVES',3,2,4),
                       WAVES_PAUSE=number('STAGED_WAVE_DELAY',2,1,10),
                       WAVES_KEEP=number('STAGED_RESERVE_PERCENT',15,0,30),
                       WAVES_ORDER='others' if cfg.get('STAGED_ORDER')=='support_first' else 'main')
        cfg['STAGED_ATTACK_ENABLED']=False
    if cfg.get('AUTO_UPGRADE_PICK_TYPES',False):
        if 'UPGRADE_PICK_BUILDINGS' not in cfg:
            from smart.building_types import TYPES,selected
            chosen=selected(cfg.get('AUTO_UPGRADE_ALLOWED_TYPES',''))
            names=[name for key,name in TYPES if key in chosen]
            cfg['UPGRADE_PICK_BUILDINGS']=','.join(names)
            if not names:cfg['AUTO_UPGRADE_BUILDINGS']=False
        cfg['AUTO_UPGRADE_PICK_TYPES']=False
    if cfg.get('LAB_PICK_TYPES',False):
        if 'UPGRADE_PICK_LAB' not in cfg:
            from smart.upgrade_selection import RESEARCH,research_selected
            chosen=research_selected(cfg.get('LAB_ALLOWED_TYPES',''))
            names=[name for key,name,_group in RESEARCH if key in chosen]
            cfg['UPGRADE_PICK_LAB']=','.join(names)
            if not names:cfg['AUTO_UPGRADE_LAB']=False
        cfg['LAB_PICK_TYPES']=False
    if cfg.get('WALL_PICK_LEVELS',False):
        if 'WALL_LEVELS' not in cfg:
            from smart.upgrade_selection import wall_selected
            levels=sorted(wall_selected(cfg.get('WALL_ALLOWED_LEVELS','')))
            cfg['WALL_LEVELS']=','.join(map(str,levels))
            if not levels:cfg['UPGRADE_WALLS']=False
        cfg['WALL_PICK_LEVELS']=False
    return cfg
